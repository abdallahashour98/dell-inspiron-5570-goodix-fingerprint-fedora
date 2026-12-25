#!/usr/bin/env python3
"""Goodix WBF (Milan) fingerprint sensor - Linux pyusb proof of concept.

The wire format implemented here was reconstructed from the Windows
driver notes in MECHANICS.md:

  * 64-byte USB frames on an interrupt IN / interrupt OUT pair
  * header      = ((cmd0 << 3) | cmd1) * 2
  * length      = payload length + 1 (the trailing checksum is counted)
  * checksum    = 0xAA - (header + len_lo + len_hi + sum(payload))
  * disabled    = 0x88
  * first frame = 3 header bytes + 61 data bytes
  * next frames = 1 continuation byte (header | 1) + 63 data bytes

The script discovers the endpoints at runtime, runs the documented init
handshake, reads the chip id and can request one image.  It never writes
firmware and never changes sensor configuration permanently.

Requirements:
    pip install pyusb
    a libusb backend (libusb-1.0-0 on Debian/Ubuntu)

Typical use:
    python3 goodix_poc.py --info
    sudo python3 goodix_poc.py --capture --out frame
    python3 goodix_poc.py --capture --out frame --timeout 6000 --verbose

If opening the device fails, install a udev rule:
    SUBSYSTEM=="usb", ATTR{idVendor}=="27c6", ATTR{idProduct}=="5301", MODE="0666"
"""

from __future__ import annotations

import argparse
import json
import os
import struct
import sys
import time
from dataclasses import dataclass, field
from typing import Optional

try:
    import usb.core
    import usb.util
except ImportError:
    sys.exit("pyusb is missing: pip install pyusb")

VID = 0x27C6
PID = 0x5301
FRAME_SIZE = 64
MAX_TRANSFER = 32 * 1024
CHECKSUM_DISABLED = 0x88
IMAGE_HEADER_LEN = 5

KNOWN_CHIPS = {
    0x2202: ("milanF", 108, 88),
    0x2207: ("milanEG", 176, 64),
    0x2208: ("milanEG", 176, 54),
    0x2205: ("milanL", 132, 112),
}
FRAME_BYTES = {
    19008: ((108, 88), (176, 54)),
    22528: ((176, 64),),
    29568: ((132, 112),),
}
COMMAND_NAMES = {
    (0, 0): "NOP",
    (2, 0): "image data",
    (3, 0): "FDT / touch data",
    (4, 0): "navigation data",
    (5, 0): "capture control",
    (6, 0): "IRQ / notification",
    (7, 0): "mode 7",
    (8, 0): "register write",
    (8, 1): "register read",
    (10, 1): "reset",
    (10, 2): "firmware update",
    (10, 4): "version",
}


# --------------------------------------------------------------------------
# Wire format
# --------------------------------------------------------------------------
def header_byte(cmd0: int, cmd1: int) -> int:
    return (((cmd0 & 0x1F) << 3) | (cmd1 & 0x07)) * 2 & 0xFF


def checksum(header: int, payload: bytes) -> int:
    length = len(payload) + 1
    total = header + (length & 0xFF) + (length >> 8) + sum(payload)
    return (0xAA - total) & 0xFF


def encode_command(
    cmd0: int, cmd1: int, payload: bytes = b"", checksum_enabled: bool = True
) -> list[bytes]:
    """Return the 64-byte frames for one command, split exactly like the driver."""
    payload = bytes(payload)
    header = header_byte(cmd0, cmd1)
    length = len(payload) + 1
    crc = checksum(header, payload) if checksum_enabled else CHECKSUM_DISABLED

    data = payload + bytes([crc])
    frames: list[bytes] = []
    offset = 0
    first = True
    while True:
        capacity = 61 if first else 63
        chunk = data[offset : offset + capacity]
        frame = bytearray(FRAME_SIZE)
        if first:
            frame[0] = header
            frame[1] = length & 0xFF
            frame[2] = length >> 8
            pos = 3
        else:
            frame[0] = header | 1
            pos = 1
        frame[pos : pos + len(chunk)] = chunk
        frames.append(bytes(frame))
        offset += len(chunk)
        first = False
        if offset >= len(data):
            return frames


@dataclass
class Response:
    header: int
    length: int
    payload: bytes
    checksum: int
    computed: int
    checksum_ok: bool
    packets: int
    cmd0: int = field(init=False)
    cmd1: int = field(init=False)
    command: str = field(init=False)

    def __post_init__(self) -> None:
        self.cmd0 = self.header >> 4
        self.cmd1 = (self.header >> 1) & 0x07
        self.command = COMMAND_NAMES.get(
            (self.cmd0, self.cmd1), f"cmd {self.cmd0}/{self.cmd1}"
        )

    @property
    def ack_only(self) -> bool:
        return self.header == CHECKSUM_DISABLED

    def hex(self, limit: int = 64) -> str:
        body = self.payload[:limit].hex(" ")
        if len(self.payload) > limit:
            body += f" ... (+{len(self.payload) - limit} bytes)"
        return body


def assemble(first: bytes, more: list[bytes]) -> Response:
    """Reassemble a response from its first frame and any continuation frames."""
    if len(first) < 3:
        raise ProtocolError(f"short USB frame ({len(first)} bytes)")
    header = first[0]
    length = first[1] | (first[2] << 8)
    if length == 0:
        raise ProtocolError("zero length field")
    if length > MAX_TRANSFER:
        raise ProtocolError(f"length {length} exceeds the 32 KiB transport buffer")

    data = bytearray(first[3:])
    for chunk in more:
        if len(data) >= length:
            break
        if len(chunk) < 2:
            raise ProtocolError("short continuation frame")
        data += chunk[1:]

    if len(data) < length:
        raise ProtocolError(f"truncated: {len(data)} of {length} bytes")
    data = data[:length]
    payload = bytes(data[:-1])
    crc = data[-1]
    computed = checksum(header, payload)
    valid = header == CHECKSUM_DISABLED or crc == computed
    return Response(header, length, payload, crc, computed, valid, 1 + len(more))


class ProtocolError(RuntimeError):
    pass


# --------------------------------------------------------------------------
# USB plumbing
# --------------------------------------------------------------------------
def find_interface(device) -> tuple[object, object, object]:
    """Pick the vendor interface that owns one IN and one OUT endpoint."""
    configuration = device.get_active_configuration()
    best = None
    for interface in configuration:
        endpoints = list(interface)
        ins = [
            ep
            for ep in endpoints
            if usb.util.endpoint_direction(ep.bEndpointAddress) == usb.util.ENDPOINT_IN
        ]
        outs = [
            ep
            for ep in endpoints
            if usb.util.endpoint_direction(ep.bEndpointAddress) == usb.util.ENDPOINT_OUT
        ]
        if not ins or not outs:
            continue

        def score(ep) -> int:
            kind = ep.bmAttributes & 0x03
            return 0 if kind == usb.util.ENDPOINT_TYPE_INTR else 1

        ins.sort(key=score)
        outs.sort(key=score)
        candidate = (interface, ins[0], outs[0])
        if best is None or score(ins[0]) < score(best[1]):
            best = candidate
    if best is None:
        raise ProtocolError("no interface with both IN and OUT endpoints")
    return best


def open_device(vid: int, pid: int, detach: bool = True):
    device = usb.core.find(idVendor=vid, idProduct=pid)
    if device is None:
        raise SystemExit(
            f"device {vid:04x}:{pid:04x} not found.\n"
            "Check `lsusb`, make sure the sensor is connected and no Windows VM owns it."
        )

    detached_interfaces = []
    if detach:
        try:
            for cfg in device:
                for intf in cfg:
                    num = intf.bInterfaceNumber
                    try:
                        if device.is_kernel_driver_active(num):
                            device.detach_kernel_driver(num)
                            detached_interfaces.append(num)
                    except (NotImplementedError, usb.core.USBError):
                        pass
        except usb.core.USBError:
            pass

    try:
        device.set_configuration()
    except usb.core.USBError as exc:
        pass

    interface, ep_in, ep_out = find_interface(device)
    number = interface.bInterfaceNumber

    try:
        usb.util.claim_interface(device, number)
    except usb.core.USBError as exc:
        raise SystemExit(
            f"cannot claim interface {number}: {exc}\n"
            "Try sudo, or install the udev rule shown in this file's docstring."
        ) from exc

    print(
        f"[+] {vid:04x}:{pid:04x} interface {number} "
        f"IN=0x{ep_in.bEndpointAddress:02x} OUT=0x{ep_out.bEndpointAddress:02x} "
        f"({endpoint_kind(ep_in)})"
    )
    return device, number, ep_in, ep_out, detached_interfaces


def endpoint_kind(ep) -> str:
    return {
        usb.util.ENDPOINT_TYPE_INTR: "interrupt",
        usb.util.ENDPOINT_TYPE_BULK: "bulk",
        usb.util.ENDPOINT_TYPE_ISO: "isochronous",
        usb.util.ENDPOINT_TYPE_CTRL: "control",
    }.get(ep.bmAttributes & 0x03, "unknown")


def close_device(device, interface_number: int, detached_interfaces: list[int]) -> None:
    try:
        usb.util.release_interface(device, interface_number)
    except usb.core.USBError:
        pass
    for num in detached_interfaces:
        try:
            device.attach_kernel_driver(num)
        except (NotImplementedError, usb.core.USBError):
            pass
    try:
        usb.util.dispose_resources(device)
    except usb.core.USBError:
        pass


def write_command(ep_out, cmd0: int, cmd1: int, payload: bytes, timeout_ms: int,
                  checksum_enabled: bool = True) -> int:
    frames = encode_command(cmd0, cmd1, payload, checksum_enabled)
    for frame in frames:
        ep_out.write(frame, timeout=timeout_ms)
    return len(frames)


def read_response(ep_in, timeout_ms: int, verbose: bool = False,
                  expect_data: bool = False) -> Response:
    first = None
    while first is None:
        first = bytes(ep_in.read(FRAME_SIZE, timeout=timeout_ms))
        if verbose:
            print(f"    <- {first.hex(' ')}")
        if len(first) == 0:
            first = None
            continue
        if len(first) < 3:
            raise ProtocolError(f"short first frame ({len(first)} bytes)")

        # If this is an ACK frame (cmd0 == 11, header 0xb0) and caller expects a data packet,
        # skip the ACK and read the actual response.
        if (first[0] >> 4) == 11 and expect_data:
            if verbose:
                echo_cmd = first[3] if len(first) > 3 else 0
                print(f"    [ack] cmd {echo_cmd >> 4}/{(echo_cmd >> 1) & 7} acknowledged, waiting for data...")
            first = None

    length = first[1] | (first[2] << 8)
    needed = max(0, length - len(first[3:]))
    more: list[bytes] = []
    while needed > 0:
        chunk = bytes(ep_in.read(FRAME_SIZE, timeout=timeout_ms))
        if verbose:
            print(f"    <- {chunk.hex(' ')}")
        if len(chunk) < 2:
            raise ProtocolError("short continuation frame")
        more.append(chunk)
        needed -= len(chunk) - 1

    response = assemble(first, more)
    if not response.checksum_ok:
        print(
            f"[!] checksum mismatch: got 0x{response.checksum:02x}, "
            f"expected 0x{response.computed:02x}",
            file=sys.stderr,
        )
    return response


def transact(ep_out, ep_in, cmd0: int, cmd1: int, payload: bytes = b"",
             timeout_ms: int = 1000, verbose: bool = False,
             expect_data: bool = False) -> Response:
    count = write_command(ep_out, cmd0, cmd1, payload, timeout_ms)
    if verbose:
        print(f"[tx] cmd {cmd0}/{cmd1} ({len(payload)} B, {count} frame(s))")
    response = read_response(ep_in, timeout_ms, verbose, expect_data=expect_data)
    if verbose:
        print(
            f"[rx] {response.command} header=0x{response.header:02x} "
            f"len={response.length} crc={'ok' if response.checksum_ok else 'BAD'}"
        )
    return response


# --------------------------------------------------------------------------
# Register helpers and handshake
# --------------------------------------------------------------------------
def write_register(ep_out, ep_in, address: int, value: int, timeout_ms: int,
                   verbose: bool = False) -> Response:
    payload = bytes([0x00, address & 0xFF, (address >> 8) & 0xFF]) + struct.pack(
        "<H", value & 0xFFFF
    )
    return transact(ep_out, ep_in, 8, 0, payload, timeout_ms, verbose, expect_data=False)


def read_register(ep_out, ep_in, address: int, length: int, timeout_ms: int,
                  verbose: bool = False) -> Response:
    payload = bytes(
        [
            0x00,
            address & 0xFF,
            (address >> 8) & 0xFF,
            length & 0xFF,
            (length >> 8) & 0xFF,
        ]
    )
    response = transact(ep_out, ep_in, 8, 1, payload, timeout_ms, verbose, expect_data=True)
    # Register values come back swapped inside each 16-bit pair.
    raw = bytearray(response.payload)
    for i in range(0, len(raw) - 1, 2):
        raw[i], raw[i + 1] = raw[i + 1], raw[i]
    response.payload = bytes(raw)
    return response


def printable(data: bytes) -> str:
    return "".join(chr(b) if 32 <= b < 127 else "." for b in data)


def guess_chip(raw_arrays: list[bytes]) -> Optional[int]:
    for data in raw_arrays:
        if len(data) >= 4:
            # Goodix Milan chip id encoding: (byte[3] << 8) | byte[0]
            val = (data[3] << 8) | data[0]
            if val in KNOWN_CHIPS:
                return val
            val2 = (data[2] << 8) | data[1]
            if val2 in KNOWN_CHIPS:
                return val2
        for blob in (data[:3], data[-3:], data[:2], data[-2:]):
            if not blob:
                continue
            for endian in ("big", "little"):
                value = int.from_bytes(blob, endian)
                if value in KNOWN_CHIPS:
                    return value
    return None


def handshake(ep_out, ep_in, timeout_ms: int, mode: int = 0x05, verbose: bool = False):
    print("[*] init handshake")
    transact(ep_out, ep_in, 0, 0, b"\x00\x00", timeout_ms, verbose, expect_data=False)
    transact(ep_out, ep_in, 10, 1, bytes([mode & 0xFF, 0x14]), timeout_ms, verbose, expect_data=True)

    version = transact(ep_out, ep_in, 10, 4, b"\x00\x00", timeout_ms, verbose, expect_data=True)
    print(f"    version bytes : {version.payload.hex(' ')}")
    print(f"    version text  : {printable(version.payload)}")
    platform = version.payload[0] if version.payload else 0
    print(
        "    platform      : "
        + {0xF0: "0xF0 (31400-byte blob)", 0xF1: "0xF1 (24352-byte blob)",
           0xF2: "0xF2 (no embedded blob)"}.get(platform, f"0x{platform:02x}")
    )

    write_register(ep_out, ep_in, 0x0008, 0x1010, timeout_ms, verbose)
    reg6 = read_register(ep_out, ep_in, 0x0006, 2, timeout_ms, verbose)
    print(f"    reg 6         : {reg6.payload.hex(' ')}")

    write_register(ep_out, ep_in, 0x0008, 0x1111, timeout_ms, verbose)
    transact(ep_out, ep_in, 10, 1, bytes([mode & 0xFF, 0x14]), timeout_ms, verbose, expect_data=True)

    reg0 = read_register(ep_out, ep_in, 0x0000, 4, timeout_ms, verbose)
    print(f"    reg 0 (id)    : {reg0.payload.hex(' ')}")

    # Read reg 0 a second time without the pair swap so the guess can look at both.
    raw0 = transact(
        ep_out,
        ep_in,
        8,
        1,
        bytes([0x00, 0x00, 0x00, 0x04, 0x00]),
        timeout_ms,
        verbose,
        expect_data=True,
    )
    chip = guess_chip([raw0.payload, reg0.payload])
    if chip is None:
        print("    chip id       : not recognised (see raw bytes above)")
    else:
        driver, width, height = KNOWN_CHIPS[chip]
        print(f"    chip id       : 0x{chip:04X} -> {driver} {width}x{height}")
    return chip


# --------------------------------------------------------------------------
# Image capture
# --------------------------------------------------------------------------
def drain(ep_in, timeout_ms: int, verbose: bool = False) -> None:
    """Consume queued notifications, if any, without failing."""
    try:
        while True:
            chunk = bytes(ep_in.read(FRAME_SIZE, timeout=min(200, timeout_ms)))
            if verbose:
                print(f"    (drain) {chunk.hex(' ')}")
    except usb.core.USBError:
        return


def capture_image(ep_out, ep_in, timeout_ms: int, chip: Optional[int],
                  verbose: bool = False) -> tuple[Response, bytes]:
    print("[*] requesting one image frame")
    drain(ep_in, timeout_ms, verbose)
    write_command(ep_out, 2, 0, b"\x01\x00", timeout_ms)
    deadline = time.monotonic() + timeout_ms / 1000.0
    while time.monotonic() < deadline:
        try:
            response = read_response(ep_in, timeout_ms=500, verbose=verbose, expect_data=False)
        except (usb.core.USBTimeoutError, usb.core.USBError):
            continue
        if response.cmd0 == 2 and len(response.payload) > IMAGE_HEADER_LEN:
            header = response.payload[:IMAGE_HEADER_LEN]
            pixels = response.payload[IMAGE_HEADER_LEN:]
            print(f"    image header : {header.hex(' ')} (meaning unresolved)")
            print(f"    pixel bytes  : {len(pixels)}")
            if chip in KNOWN_CHIPS:
                driver, width, height = KNOWN_CHIPS[chip]
                expected = width * height * 2
                print(
                    f"    geometry     : {driver} {width}x{height} "
                    f"(expected {expected} bytes, {'match' if expected == len(pixels) else 'MISMATCH'})"
                )
            elif len(pixels) in FRAME_BYTES:
                print(f"    geometry     : candidate {FRAME_BYTES[len(pixels)]}")
            if len(pixels) % 2:
                print("[!] pixel payload has an odd length", file=sys.stderr)
            return response, pixels
        if verbose:
            print(f"    skipped {response.command} packet")
    raise ProtocolError(f"no image packet within {timeout_ms} ms")


def write_outputs(base: str, response: Response, pixels: bytes) -> None:
    raw_path = base + ".raw"
    with open(raw_path, "wb") as handle:
        handle.write(pixels)
    print(f"[+] wrote {raw_path} ({len(pixels)} bytes)")

    pgm_path = base + ".pgm"
    geometry = FRAME_BYTES.get(len(pixels))
    if geometry:
        width, height = geometry[0]
        with open(pgm_path, "wb") as handle:
            handle.write(f"P5\n{width} {height}\n65535\n".encode("ascii"))
            for i in range(0, len(pixels) - 1, 2):
                sample = pixels[i] | (pixels[i + 1] << 8)
                handle.write(struct.pack(">H", sample))
        print(f"[+] wrote {pgm_path} ({width}x{height}, 16-bit PGM)")
    else:
        print("[!] pixel count does not match a known sensor, skipping PGM")

    meta_path = base + ".json"
    metadata = {
        "vid": f"0x{VID:04x}",
        "pid": f"0x{PID:04x}",
        "header": response.payload[:IMAGE_HEADER_LEN].hex(" "),
        "header_meaning": "unresolved; skipped by milanFusb.dll",
        "pixel_bytes": len(pixels),
        "packets": response.packets,
        "checksum": f"0x{response.checksum:02x}",
        "checksum_ok": response.checksum_ok,
        "geometry_candidates": [f"{w}x{h}" for w, h in FRAME_BYTES.get(len(pixels), ())],
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
    }
    with open(meta_path, "w", encoding="utf-8") as handle:
        json.dump(metadata, handle, indent=2)
    print(f"[+] wrote {meta_path}")


# --------------------------------------------------------------------------
# CLI
# --------------------------------------------------------------------------
def parse_int(text: str) -> int:
    return int(text, 0)


def main(argv: Optional[list[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Goodix WBF (Milan) USB protocol proof of concept"
    )
    parser.add_argument("--vid", type=parse_int, default=VID)
    parser.add_argument("--pid", type=parse_int, default=PID)
    parser.add_argument("--timeout", type=int, default=2000,
                        help="USB timeout in ms (use ~6000 for image capture)")
    parser.add_argument("--mode", type=parse_int, default=0x05,
                        help="reset mode byte, 0x05 by default")
    parser.add_argument("--info", action="store_true",
                        help="run the handshake and print version/chip id")
    parser.add_argument("--capture", action="store_true",
                        help="request one image after the handshake")
    parser.add_argument("--out", default="goodix_frame",
                        help="output basename for .raw/.pgm/.json")
    parser.add_argument("--no-init", action="store_true",
                        help="skip the init handshake")
    parser.add_argument("--no-detach", action="store_true",
                        help="do not detach a kernel driver")
    parser.add_argument("--verbose", action="store_true",
                        help="print every USB frame")
    args = parser.parse_args(argv)

    if not args.info and not args.capture:
        args.info = True

    device = interface_number = None
    detached: list[int] = []
    ep_in = ep_out = None
    try:
        device, interface_number, ep_in, ep_out, detached = open_device(
            args.vid, args.pid, detach=not args.no_detach
        )
        chip = None
        if not args.no_init:
            chip = handshake(ep_out, ep_in, args.timeout, args.mode, args.verbose)

        if args.capture:
            response, pixels = capture_image(
                ep_out, ep_in, args.timeout, chip, args.verbose
            )
            if not response.checksum_ok:
                print("[!] the frame checksum is invalid", file=sys.stderr)
            write_outputs(args.out, response, pixels)

        return 0
    except ProtocolError as exc:
        print(f"[x] protocol error: {exc}", file=sys.stderr)
        return 1
    except usb.core.USBTimeoutError:
        print("[x] USB timeout: no response from the sensor", file=sys.stderr)
        return 1
    except usb.core.USBError as exc:
        print(f"[x] USB error: {exc}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("\n[!] interrupted", file=sys.stderr)
        return 130
    finally:
        if device is not None and interface_number is not None:
            close_device(device, interface_number, detached)


if __name__ == "__main__":
    sys.exit(main())
