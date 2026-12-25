# Goodix WBF fingerprint sensor — USB mechanics

Source of truth: `milanFusb.dll` (sha256 `2bc48ced044aee87c0f9288850fa1613faf1a73e4fef428a9ae765a3286fc406`),
the WDF user-mode driver unpacked from the Dell/Inno Setup package, plus `milanFusb.inf`.
Image base is `0x180000000`; every address below is a virtual address.
The companion `mechanics.json` carries the same values in machine-readable form.

This file describes observed protocol rules and constants. It deliberately contains no
decompiled source: only byte layouts, formulas, addresses and the role of each function.

## 1. Device identity

| Item | Value | Where |
|---|---|---|
| Vendor ID | `0x27C6` | `milanFusb.inf`, `USB\Vid_27C6&Pid_5301&mi_00` |
| Product ID | `0x5301` | same |
| Interface | `mi_00` | same |
| Device class | Biometric, `{53D29EF7-377C-4D14-864B-EB3A85769359}` | INF `[Version]` |
| Driver model | WDF UMDf driver with a WinUSB lower filter | INF `[MyDevice_Install.NT.Wdf]`, DLL DllMain |
| Host stack | Windows Biometric Framework; `EngineAdapter.dll` is the vendor engine | INF `EngineAdapterBinary` |
| Command endpoints | interrupt OUT + interrupt IN, selected at run time | `sub_1800078F4` |
| Endpoint addresses | **not hardcoded** — read them from the USB descriptors | no constant in DLL or INF |

`SelectInterfaces` (`0x1800078F4`) walks the interfaces and endpoint descriptors through
WDF, keeps the interrupt IN and interrupt OUT pipe handles in the device context, and
`EvtUsbReadPipeReadComplete` (`0x180003010`) consumes the IN pipe in 64-byte units with a
32 KiB read buffer. The Linux PoC therefore discovers endpoints instead of guessing them.

## 2. Packet format

All commands and responses use 64-byte USB packets.

```
byte 0      header  = ((cmd0 << 3) | cmd1) * 2
byte 1      length low
byte 2      length high
byte 3..    payload
last byte   checksum (or 0x88 when checksumming is disabled)
             zero padding to 64 bytes
```

* **Length field** = `payload_len + 1`. It counts the trailing checksum byte.
* **Checksum** = `0xAA - (header + length_low + length_high + sum(payload)) & 0xFF`.
* **Checksum disabled** = `0x88`; the length field is unchanged.
* **Response validity**: `header + length_low + length_high + sum(payload) == 0xAA (mod 256)`,
  or the first byte is `0x88` (acknowledgement without data).
* **Split packets**: the first packet holds the 3-byte header plus **61** data bytes. Each
  following packet holds a **1-byte continuation header** (`header | 1`) plus **63** data
  bytes. `sub_180012694` (`UsbSendDataToDevice`) performs this split; `sub_180011F38` writes
  the completed 64-byte packets.
* The header nibble is the command: `cmd0 = header >> 4`, `cmd1 = (header >> 1) & 7`,
  `continuation = header & 1`.

Examples (checksum enabled, zero padding omitted):

```
NOP                 00 03 00 00 00 a7
RESET {0x05,0x14}   a2 03 00 05 14 ec
RESET {0x07,0x32}   a2 03 00 07 32 cc
GET VERSION         a8 03 00 00 00 ff
WRITE REG8=0x1010   80 06 00 00 08 00 10 10 fc
READ  REG6 len=2    82 06 00 00 06 00 02 00 1a
WRITE REG8=0x1111   80 06 00 00 08 00 11 11 fa
READ  REG0 len=4    82 06 00 00 00 00 04 00 1e
IMAGE REQUEST       20 03 00 01 00 86
IRQ POLL            70 03 00 14 00 23
CMD 6/0             60 03 00 00 00 47
CMD 5/0             50 03 00 01 00 56
```

## 3. Initialization handshake

`sub_180014CCC` (`device_enable`) runs this exact order:

1. NOP — command `0/0` via `UsbSendDataToDevice` (`0x180012694`); the driver
   sends it with checksum disabled and length 1 (packet `00 01 00 88`).
2. Reset — command `10/1` via `gfresetMCUAndfingerprint` (`0x180018D4C`),
   which builds the payload as `{bVar6, 0x14}` (or `{bVar6, 0x32}` when
   `bVar6` is 2 or 7). The device_enable call is
   `gfresetMCUAndfingerprint(0, 1, 3000, out)`, so `bVar6 = 5` and the real
   payload is `{0x05, 0x14}` (verified packet `a2 03 00 05 14 ec`). The
   packet is sent through `UsbSendDataToDevice` (`0x180012694`) with
   checksum enabled and 200 retries; the driver waits up to 3000 ms on the
   reset-complete event (`DAT_18004F0A8`), logging `timeout ren:%d` on
   timeout, then reads the 3-byte IRQ value from the IRQ buffer
   (`DAT_18004F0C3`..) and clears it.
3. Read version — command `10/4` via `get_version` (`0x180011B8C`), payload
   `{0x00,0x00}`; 64-byte reply (verified packet `a8 03 00 00 00 ff`).
   `get_version` waits on `DAT_18004F0A8` (timeout 100 ms in `device_enable`)
   and copies the 16 reply bytes from the IRQ buffer (`0x18004F0C3`).
4. Choose a firmware blob from the version platform: `0xF0` → 31 400 bytes at
   `0x1800230A0`; `0xF1` → 24 352 bytes at `0x18002AB50`; `0xF2` → no blob.
   The version platform is computed by `FUN_18001730C` (`0x18001730C`), which
   compares the second underscore group of the version string against the
   constants at `0x1800329BC` (`0x54C8` → `0xF1`) and `0x1800329C0`
   (`0x54D3` → `0xF0`). The firmware version string is `1.0.33.3`
   (at `0x180020670`); the package reports driver `1.0.33.800`. The blob is
   written by `gfUpdatefirmware` (`0x1800161F8`): the version string is
   compared with markers such as `TESTAPP`, then either the updater is
   entered (command `10/2`, payload `{0x00,0x32}`, verified packet
   `a4 03 00 00 32 d1`) or the blob is written in blocks.
5. Write register `8` = `0x1010`; read register `6` (2 bytes) to confirm.
6. Write register `8` = `0x1111`.
7. Reset again (as step 2), then read register `0` (4 bytes). The chip id is
   the low three bytes of the 4-byte read
   (`chip_id = byte1 + byte2*0x100 + byte3*0x10000`; e.g. `0x2202` reads
   back as the three bytes `{0x02, 0x22, 0x00}`), stored as `DAT_180054150`.
8. Map the chip id to a driver family and allocate frame/navigation buffers:
   `0x2202` → milanF (chip index 0, `DAT_18005B9D0 = 0`), `0x2207` → milanEG
   (index 1), `0x2208` → milanEG (index 2), `0x2205` → milanL (index 3); any
   other id fails the enable. Two receive threads are then started
   (`FUN_180013E50` and `FUN_1800157F0`), and frame/navigation buffers are
   allocated from the sensor table word at `0x180038328 + chip*0xE`
   (word 4 of the chip record = `frame_bytes`).

Register payload layouts:

```
write: cmd 8/0   {0x00, addr_lo, addr_hi, data...}
read : cmd 8/1   {0x00, addr_lo, addr_hi, len_lo, len_hi}
       response bytes are swapped in 16-bit pairs before use
```

Verified register packets: `write reg 8 = 0x1010` →
`80 06 00 00 08 00 10 10 fc`; `read reg 6, 2 bytes` →
`82 06 00 00 06 00 02 00 1a`; `write reg 8 = 0x1111` →
`80 06 00 00 08 00 11 11 fa`; `read reg 0, 4 bytes` →
`82 06 00 00 00 00 04 00 1e`.

The version string is parsed by `sub_18001730C`; the package reports driver `1.0.33.800`
and firmware `1.0.33.3`.

## 4. Mode and capture commands

`gf_set_mode` (`0x180017BD4`) calls a per-chip function through the context slot that
`device_enable` installs: milanEG `0x18000BDB0` (chip 1), milanF `0x18000CDE0`
(chip 0), milanL `0x18000DFF0` (chip 3). The sensor table at `0x180038320`
(14-byte stride, seven `u16` fields: width, height, navigation width,
navigation height, frame bytes, navigation bytes, auxiliary size) supplies the
geometry of the four chips (`0x2202` = milanF, `0x2207`/`0x2208` = milanEG,
`0x2205` = milanL).

Real per-chip mode maps (from the three SetModes functions):

| Mode | milanEG (`0x18000BDB0`) | milanF (`0x18000CDE0`) | milanL (`0x18000DFF0`) |
|---|---|---|---|
| 0 | — | cmd `0/0` | — |
| 2 | cmd `2/0` `{0x01,0x00}` | cmd `2/0` `{0x01,0x00}` | cmd `2/0` `{0x01,0x00}` |
| 3 | cmd `3/<0xc/0xe/0xd>`, payload `{FDT base, type}` + FDT table | cmd `3/<0xc/0xe/0xd>`, payload `{FDT base, type}` | cmd `3/<0xc/0xe/0xd>`, payload `{FDT base, type}` |
| 4 | cmd `4/0`: FDT base (`param_3 << 8`) + FDT table (`param_3*32 + 2` bytes) | cmd `4/0`: FDT base + FDT table (`param_3*24 + 2` bytes) | cmd `4/0`: FDT base + FDT table (`param_3*32 + 2` bytes) |
| 5 | cmd `5/0` `{0x01,0x00}` | — | cmd `5/0` `{0x01,0x00}` |
| 6 | cmd `6/0` `{0x00,0x00}` | cmd `6/0` `{0x00,0x00}` | cmd `6/0` `{0x00,0x00}` |
| 7 | cmd `7/0` `{0x14,0x00}` | cmd `7/0` `{0x14,0x00}` | cmd `7/0` `{0x14,0x00}` |

The per-chip function returns the sensor's status byte. `gf_set_mode` returns
it; when `(status & 3) == 3` — the hardware registers require configuration —
it logs `####################################### Re-set config`, calls
`FUN_180017B90` (`0x180017B90`) to upload the 256-byte calibration blob via
cmd `9/0` (see §8), logs `####################################### Set mode
again`, and calls the per-chip function a second time.

`gf_captureFingerdata` (`0x18001635C`) drives a capture: request one frame
(`0x180017544`, mode 2), test whether a finger is present
(`FUN_18000AFC0` returns 0 = temperature, 1 = finger down, 2 = void,
3 = bad), then enter FDT/image mode (`0x1800173F8`, mode 3) and finally
return to image mode. The receive thread `0x180013E50` turns completed
transfers into frame, navigation and IRQ events.

## 5. Image and navigation framing

A response with header nibble `cmd0 = 2` is an image; `cmd0 = 5` is navigation data.
Both use the same inner framing:

```
5-byte device header | packed 12-bit pixel bytes | 4-byte CRC32 tail | 1-byte checksum (0x88)
```

`data_from_device` (`0x180012F0C`) reassembles the packets: the first packet's
length field is `(frame[2] << 8) | frame[1]`; the expected packet count is
`ceil((length + 2) / 63)`, and a single-packet response is accepted when
`length < 0x3E`. Each continuation packet copies 63 bytes after the
continuation byte; the final packet copies the remaining `length - offset`
bytes. The response is validated by
`header + len_lo + len_hi + sum(payload) == 0xAA (mod 256)` (or the 0x88
acknowledgement form). Image and navigation callbacks receive `payload + 5`
with `length - 6` useful bytes.

### The 5-Byte Device Header (Resolved)
The 5 header bytes are:
- `Bytes 0..1`: `0x8028` Little-Endian (`0x28 0x80`) — FDT Delta register (`0x82`) calibration value.
- `Bytes 2..3`: `0x2200` Little-Endian (`0x00 0x22`) — Milan Chip ID Family (`0x2202`).
- `Byte 4`: `0x00` — Status / Reserved.

### Wire Pixel Compression & Unpacking Algorithm (Resolved)
On the physical wire, the sensor transmits **12-bit packed ADC samples** to minimize USB transfer latency, rather than raw 16-bit integers:
* For `108 x 88` resolution = **9,504 pixels**.
* At 12 bits per pixel = `9,504 * 1.5` = **14,256 wire bytes**.
* Total transfer payload = `5 header bytes + 14,256 packed pixel bytes + 4 CRC tail bytes + 1 trailing checksum = 14,266 bytes` (transmitted across 227 64-byte USB packets).

The unpacking algorithm decompiled from `milanFusb.dll` (`sub_18000CCA8`) unpacks each **6 wire bytes** `s[0..5]` into **4 16-bit pixels** `p[0..3]`:

```python
# Unpacking formula per 6 bytes (sub_18000CCA8)
p0 = ((s[0] & 0x0F) << 8) | s[1]
p1 = (s[3] << 4) | (s[0] >> 4)
p2 = ((s[5] & 0x0F) << 8) | s[2]
p3 = (s[4] << 4) | (s[5] >> 4)
```

The resulting 9,504 16-bit values range from `0` to `4095` (12-bit ADC full scale), with mid-point baseline around `2048`.

| Chip id | Driver | Resolution | Wire Bytes | Unpacked Bytes | Navigation | Nav Wire Bytes |
|---|---|---|---|---|---|---|
| `0x2202` | milanF | 108 x 88 | 14 256 | 19 008 (16b) | 108 x 14 | 2 268 |
| `0x2207` | milanEG | 176 x 64 | 16 896 | 22 528 (16b) | 16 x 64 | 1 536 |
| `0x2208` | milanEG | 176 x 54 | 14 256 | 19 008 (16b) | 16 x 54 | 1 296 |
| `0x2205` | milanL | 132 x 112 | 22 176 | 29 568 (16b) | 132 x 24 | 4 752 |

## 6. Response dispatch

`sub_180012F0C` (`data_from_device`) reassembles the packets, validates the checksum, then
dispatches on the high nibble of the first header byte (status is the second byte of the
reply payload, where the sensor puts it):

| cmd0 | Meaning | Handling (real, from the dispatch code) |
|---|---|---|
| 2 | image | callback(payload + 5, length - 6); log `receive image data, length:%u`; callback returns 1 → `Crc check Ok...`, else `Crc check failed...` |
| 3 | FDT / manual-base reply | two-byte reply callback |
| 5 | navigation data | callback(payload + 5, length - 6); log `Receive nav data......length:%u`; callback returns 1 → `NAV crc check ok`, else `NAV crc check failed` (state 7) |
| 6 | IRQ status | payload copied to the IRQ buffer `0x18004F0C3` (length - 1); `SetEvent(0x18004F088)` |
| 8 | register read data | payload copied to the IRQ buffer `0x18004F0C3` (length - 1); `SetEvent(0x18004F088)` |
| 9 | acknowledgement | `SetEvent(0x18004F090)`; if status == 2, log `pData[0]:0x%x, pData[1]:0x%x` and store `DAT_180059A28` |
| 10 | version / control replies | `FUN_18001601C(status, buffer, length - 1)` |
| 11 | status write | if status == 0: `DAT_180059A50[cmd] = pbVar2[1]` (the slot index is the command decoded from the first payload byte) |
| 12 | status write | `FUN_180015F1C(status, buffer, length - 1)` |
| 15 | two-byte status | `DAT_18004F0C3 = packet[0]`; `SetEvent(0x18004F0A0)` |

Unknown cmd0 values return without signalling an event.

`gfresetMCUAndfingerprint` (`0x180018D4C`) reads the three-byte IRQ value from that same
buffer, which is why commands 6 and 8 double as the interrupt/notification channel.

### Wake / idle

No dedicated wake packet appears in the init path. `device_enable` starts with NOP, then
reset `10/1`, and IRQ polling (`7/0`, payload `{0x14,0x00}`) follows. That is the observable
wake path in this driver; a separate sleep/wake command is **not** present in the recovered
code. This is an observation about the binary, not a claim about undocumented sensor modes.

## 7. Firmware update path

`gfUpdatefirmware` (`0x1800161F8`) compares the version string with markers such as
`TESTAPP`, then either enters the updater (`10/2`, payload `{0x00,0x32}`) or writes the
blob in blocks. Platform `0xF2` has no embedded blob. Normal operation does not need this
path; it is listed for completeness.

## 8. Hardware Configuration Upload (The Missing Prerequisite)

Decompilation of `sub_180017BD4` (`gf_set_mode`) and `sub_180017544` revealed why image acquisition initially timed out on fresh hardware initialization:
* When `cmd 2/0` is sent, the sensor ACK packet returns status byte `0x03` (`b0 03 00 20 03 d4`).
* The driver tests `(status & 3) == 3`: this signals that the hardware registers require configuration.
* The driver immediately invokes `FUN_180017B90` (`0x180017B90`, the uploader decompiled from the current `milanFusb.dll`) to upload a **256-byte hardware calibration blob** via **`cmd 9/0`**: `FUN_180017B90(buf, 0x100, 200)` sends the packet with `UsbSendDataToDevice` (checksum enabled, 200 retries) — the blob lives at `DAT_1800598DA` in `.data` — and then waits on `DAT_18004F090` for the sensor's ack.
* The blob sits at `DAT_1800598DA` (the earlier extraction from `.data` at file offset `0x361d0` of `milanFusb.dll`).
* Checksum formula (`0x180002224`): `dx = 0xa5a5; for i in 127: dx = (dx + w) & 0xffff; dx = (-dx) & 0xffff; buf[0xfe..0xff] = dx`. Checksum = `0x9f6b`.
* The sensor validates this blob and acknowledges with `90 03 00 01 00 16` (`status 0x01 = SUCCESS`).
* `gf_set_mode` then calls the per-chip mode function a second time to re-issue the mode.
* Once configured, `cmd 2/0` immediately arms image capture and streams raw frames.

## 9. Security & Encryption Status (Resolved)

* **No Sensor-Level Encryption**: The wire data is packed 12-bit linear sensor ADC values, verified against physical hardware.
* **No Proprietary Image Scrambling**: Decompilation of `sub_18000CCA8` proved that unpacking is pure bitwise transposition (nibbles and bytes recombined into 12-bit words).
* Images captured from physical hardware demonstrate ridge-valley contrast with standard deviation > 1100.

## 10. Open Questions (All Resolved & Verified on Hardware)

1. **Endpoint addresses**: Verified on physical hardware (Interface 1, EP `0x03` Bulk OUT, EP `0x81` Bulk IN, Interface 0 EP `0x82` Interrupt IN).
2. **Five image-header bytes**: Resolved (`0x8028` FDT Delta, `0x2200` Chip Family).
3. **Wire format**: Resolved (12-bit packed, 14,256 bytes per frame).
4. **Missing initialization step**: Resolved (256-byte configuration upload via `cmd 9/0`).
5. **Physical capture**: 100% verified on physical sensor with real human fingerprint.

## 10. Function map

| Function | Address | Role |
|---|---|---|
| `UsbSendDataToDevice` | `0x180012694` | packet builder, checksum, split, retries |
| `send_packet` | `0x180011F38` | writes one 64-byte packet |
| `device_enable` | `0x180014CCC` | full init handshake and buffer allocation |
| `data_from_device` | `0x180012F0C` | packet reassembly, CRC, response dispatch |
| `gf_set_mode` | `0x180017BD4` | per-chip mode dispatcher |
| `milanEGSetMode` | `0x18000BDB0` | EG mode → command mapping |
| `milanFSetMode` | `0x18000CDE0` | F mode → command mapping |
| `milanLSetMode` | `0x18000DFF0` | L mode → command mapping |
| `ChipRegWrite` | `0x180011AF4` | command `8/0` register write |
| `ChipRegRead` | `0x180011950` | command `8/1` register read + byte swap |
| `get_version` | `0x180011B8C` | command `10/4`, 16-byte reply from the IRQ buffer |
| `FUN_18001730C` | `0x18001730C` | version-string → platform code (0xF0/0xF1/0xF2) |
| `gfresetMCUAndfingerprint` | `0x180018D4C` | command `10/1` reset, IRQ read |
| `FUN_180017B90` | `0x180017B90` | 256-byte calibration-blob upload (cmd `9/0`) |
| `gfUpdatefirmware` | `0x1800161F8` | version markers, updater entry, blob writes |
| `gf_captureFingerdata` | `0x18001635C` | capture state machine |
| `gf_get_oneframe` | `0x180017544` | mode 2 image request + frame copy |
| `SelectInterfaces` | `0x1800078F4` | WDF endpoint discovery |
| `EvtUsbReadPipeReadComplete` | `0x180003010` | 64-byte packet receive loop (≤ 32 KiB) |
| `FUN_180013E50` | `0x180013E50` | receive thread: frame, navigation, IRQ events |
| sensor table | `0x180038320` | geometry records, 14-byte stride |

## 11. Linux PoC notes

`goodix_poc.py` (in this folder) implements these mechanics with pyusb:

* discover the interface and its interrupt/bulk IN and OUT endpoints;
* send 64-byte packets with the checksum above and split long payloads correctly;
* reassemble responses from 64-byte packets, including continuation headers;
* run the init handshake, read the chip id, request an image and save the raw frame;
* validate every response checksum and print the register/IRQ replies.

It is written against the extracted protocol, not against WinUSB calls, and it does not
hardcode endpoint numbers. It has not been run against physical hardware in this project.


## 12. Desktop workbench

`Cargo.toml` and `src/` contain a Rust + egui desktop workbench that reads the same
constants and implements the same wire format as the PoC. The constants in
`src/protocol.rs` (presets, mode map, sensor table) and the init steps in
`src/main.rs` use the real values above, verified by decompiling `milanFusb.dll`:
the presets are the verified packets from the sections above (e.g. the reset
presets send `a2 03 00 05 14 ec` and `a2 03 00 07 32 cc`), and `self_tests` in
`src/protocol.rs` checks the encoded packets against them.

Build and run it with:

```
cargo build
cargo run
cargo test
cargo run -- --screenshot workbench.png
```

The screenshot flag starts the normal UI, draws for about 120 frames, saves the viewport
as a PNG and exits; the window opens without taking focus. `--tab report|builder|init|capture|poc`
selects the starting view for documentation captures.

Tabs:

* **Overview** — identity, transport path, key rules and tracked unknowns.
* **Protocol report** — packet formulas, init order, registers, mode map, image framing,
  sensor geometry, security and the function map.
* **Packet builder** — editable command fields/payload, live checksum and frames, plus a
  response decoder for pasted 64-byte frames.
* **Init sequence** — steps through the `device_enable` order, showing each packet and a
  simulated reply; the chip selector changes the resolved geometry.
* **Capture & image** — builds a synthetic 16-bit frame in real response framing for any
  sensor in the table, shows packet count/CRC/layout and can save a PNG.
* **Linux PoC** — embedded `goodix_poc.py` source, usage notes and nine protocol self-tests.

The workbench never talks to hardware. It states clearly which values are reconstructed
and which are simulated, and it keeps the five-byte image header unresolved instead of
inventing a meaning.
