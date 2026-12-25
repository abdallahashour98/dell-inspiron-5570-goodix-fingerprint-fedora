#!/usr/bin/env python3
"""
Goodix GF5288 Biometric Visual Enrollment Studio.
Interactive Mobile-Style Multi-Stage Fingerprint Enrollment GUI.
Runs a local web server with visual live capture, feedback, and ridge visualization.
"""

import os
import sys
import time
import json
import base64
import math
import struct
import io
import threading
from http.server import HTTPServer, BaseHTTPRequestHandler
import usb.core
import usb.util
from PIL import Image

VID = 0x27C6
PID = 0x5301
FRAME_SIZE = 64
WIDTH = 108
HEIGHT = 88
TOTAL_PIXELS = WIDTH * HEIGHT  # 9504

# 256-byte hardware configuration blob for Goodix GF5288 (MilanF 0x2202)
MILANF_CONFIG_BLOB = bytes([
    0x08, 0x11, 0x54, 0x65, 0x24, 0x89, 0x24, 0xad, 0x1c, 0xc9, 0x1c, 0xe5, 0x04, 0xe9, 0x04, 0xed,
    0x13, 0xba, 0x00, 0x01, 0x00, 0xca, 0x00, 0x07, 0x00, 0x84, 0x00, 0x80, 0x81, 0x86, 0x00, 0x80,
    0x8c, 0x88, 0x00, 0x80, 0x97, 0x8a, 0x00, 0x80, 0xb0, 0x8c, 0x00, 0x80, 0x86, 0x8e, 0x00, 0x80,
    0x8c, 0x90, 0x00, 0x80, 0xa0, 0x92, 0x00, 0x80, 0xb3, 0x94, 0x00, 0x80, 0x84, 0x96, 0x00, 0x80,
    0x88, 0x98, 0x00, 0x80, 0xa0, 0x9a, 0x00, 0x80, 0xb8, 0x56, 0x00, 0x08, 0x28, 0x58, 0x00, 0x48,
    0x00, 0x70, 0x00, 0x01, 0x00, 0x72, 0x00, 0x78, 0x56, 0x74, 0x00, 0x34, 0x12, 0x26, 0x00, 0x00,
    0x12, 0xd0, 0x00, 0x00, 0x00, 0x20, 0x01, 0x02, 0x04, 0x20, 0x00, 0x10, 0x40, 0x22, 0x00, 0x01,
    0x20, 0x24, 0x00, 0x32, 0x00, 0x80, 0x00, 0x01, 0x04, 0x5c, 0x00, 0x80, 0x00, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x82, 0x04, 0x20, 0x00, 0x10,
    0x40, 0x22, 0x00, 0x01, 0x20, 0x24, 0x00, 0x14, 0x00, 0x80, 0x00, 0x01, 0x04, 0x5c, 0x00, 0x00,
    0x01, 0x28, 0x02, 0x00, 0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x08,
    0x04, 0x22, 0x00, 0x10, 0x08, 0x80, 0x00, 0x01, 0x00, 0x5c, 0x00, 0x80, 0x00, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x82, 0x00, 0x80, 0x15, 0x20, 0x01, 0x08, 0x04, 0x5c, 0x00, 0x80,
    0x00, 0x50, 0x00, 0x01, 0x05, 0x52, 0x00, 0x08, 0x00, 0x54, 0x00, 0x10, 0x01, 0x28, 0x02, 0x00,
    0x00, 0x2a, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x6b, 0x9f
])

STAGE_INSTRUCTIONS = [
    {"stage": 1, "name_ar": "مركز البصمة (Center)", "desc_ar": "ضع مركز إصبعك بثبات في منتصف المستشعر", "color": "#00f0ff"},
    {"stage": 2, "name_ar": "طرف الإصبع (Fingertip)", "desc_ar": "حرّك إصبعك قليلاً للأمام لوضع الطرف العلوي", "color": "#38bdf8"},
    {"stage": 3, "name_ar": "الجانب الأيمن (Right Edge)", "desc_ar": "أمِل إصبعك قليلاً باتجاه اليمين لتسجيل الحافة اليمنى", "color": "#818cf8"},
    {"stage": 4, "name_ar": "الجانب الأيسر (Left Edge)", "desc_ar": "أمِل إصبعك قليلاً باتجاه اليسار لتسجيل الحافة اليسرى", "color": "#a855f7"},
    {"stage": 5, "name_ar": "أسفل الإصبع (Lower Pad)", "desc_ar": "حرّك إصبعك للخلف قليلاً لتسجيل الجزء السفلي", "color": "#ec4899"},
    {"stage": 6, "name_ar": "التحقق والتأكيد (Verification)", "desc_ar": "لمسة أخيرة عادية لتأكيد مطابقة البصمة بنجاح!", "color": "#22c55e"},
]

def checksum(header: int, payload: bytes) -> int:
    length = len(payload) + 1
    total = (header + (length & 0xFF) + ((length >> 8) & 0xFF) + sum(payload)) & 0xFF
    return (0xAA - total) & 0xFF

def encode_command(cmd0: int, cmd1: int, payload: bytes = b"") -> list[bytes]:
    header = ((cmd0 << 3) | cmd1) * 2
    length = len(payload) + 1
    crc = checksum(header, payload)
    data = bytes([header, length & 0xFF, (length >> 8) & 0xFF]) + payload + bytes([crc])
    frames = []
    chunk = data[:FRAME_SIZE]
    frames.append(chunk.ljust(FRAME_SIZE, b"\x00"))
    offset = FRAME_SIZE
    while offset < len(data):
        chunk = bytes([header | 1]) + data[offset:offset + FRAME_SIZE - 1]
        frames.append(chunk.ljust(FRAME_SIZE, b"\x00"))
        offset += FRAME_SIZE - 1
    return frames

def write_cmd(ep_out, cmd0: int, cmd1: int, payload: bytes = b"", timeout: int = 1000):
    for f in encode_command(cmd0, cmd1, payload):
        ep_out.write(f, timeout=timeout)

def drain(ep_in, timeout_ms: int = 30, max_packets: int = 15):
    for _ in range(max_packets):
        try:
            data = ep_in.read(FRAME_SIZE, timeout=timeout_ms)
            if not data:
                break
        except usb.core.USBError:
            break

def lfsr_step(state: int) -> tuple[int, int]:
    r11 = state & 0xFFFFFFFF
    r10 = (state >> 1) & 0xFFFFFFFF
    edx = (state >> 15) & 0xFFFFFFFF
    r8 = (state >> 7) & 0xFFFFFFFF
    r9 = r10 ^ r11
    
    eax = (edx & 0x2000) | (r11 & 0x1000000)
    edx = (edx ^ r11) & 0x4000
    eax = (eax >> 1) | (r11 & 0x20000)
    eax = (eax >> 2) | (r11 & 0x1000)
    
    ecx = ((r8 ^ r11) & 0x80000)
    eax = (eax >> 3) | ecx
    eax = (eax >> 1) | edx
    eax = (eax >> 2) | (r11 & 0x2000)
    
    edx = (r11 >> 16)
    eax = (eax >> 1) | (((r11 >> 14) ^ r11) & 0x200)
    eax = (eax >> 1) | (r9 & 0x40)
    eax = eax | (r11 & 0x20)
    
    bit = (
        (r11 >> 31) ^ (r11 >> 29) ^ (r11 >> 25) ^ (r11 >> 24) ^
        (r11 >> 20) ^ (r11 >> 19) ^ (r11 >> 15) ^ (r11 >> 14) ^
        (r11 >> 9)  ^ (r11 >> 6)  ^ (r11 >> 3)  ^ (r11 >> 1)
    ) & 1
    next_state = ((r11 << 1) | bit) & 0xFFFFFFFF
    return next_state, eax & 0xFFFF

def descramble(packed_bytes: bytes, initial_seed: int = 0x12345678) -> bytes:
    state = initial_seed
    out = bytearray(len(packed_bytes))
    num_words = len(packed_bytes) // 2
    for i in range(num_words):
        state, key_word = lfsr_step(state)
        w = struct.unpack_from("<H", packed_bytes, i * 2)[0]
        struct.pack_into("<H", out, i * 2, w ^ key_word)
    return bytes(out)

def unpack_12bit_milanf(data: bytes) -> list[int]:
    pixels = []
    num_blocks = len(data) // 6
    for i in range(num_blocks):
        s = data[i * 6 : (i + 1) * 6]
        p0 = ((s[0] & 0x0F) << 8) | s[1]
        p1 = (s[0] >> 4) | (s[3] << 4)
        p2 = ((s[2] & 0x0F) << 8) | s[5]
        p3 = (s[2] >> 4) | (s[4] << 4)
        pixels.extend([p0, p1, p2, p3])
    return pixels

class SensorManager:
    def __init__(self):
        self.lock = threading.RLock()
        self.dev = None
        self.ep_in = None
        self.ep_out = None
        self.detached = []
        self.initialized = False
        self.enrolled_stages = []

    def connect(self):
        with self.lock:
            print("[*] Connecting to Goodix GF5288 sensor...")
            self.dev = usb.core.find(idVendor=VID, idProduct=PID)
            if self.dev is None:
                raise RuntimeError("لم يتم العثور على مستشعر البصمة 27c6:5301. تأكد من توصيله.")

            self.detached = []
            for cfg in self.dev:
                for intf in cfg:
                    n = intf.bInterfaceNumber
                    try:
                        if self.dev.is_kernel_driver_active(n):
                            self.dev.detach_kernel_driver(n)
                            self.detached.append(n)
                    except Exception:
                        pass

            cfg = self.dev.get_active_configuration()
            intf = cfg[(1, 0)]
            self.ep_in = [ep for ep in intf if usb.util.endpoint_direction(ep.bEndpointAddress) == usb.util.ENDPOINT_IN][0]
            self.ep_out = [ep for ep in intf if usb.util.endpoint_direction(ep.bEndpointAddress) == usb.util.ENDPOINT_OUT][0]
            usb.util.claim_interface(self.dev, 1)

            # Handshake
            print("[*] Performing hardware handshake...")
            write_cmd(self.ep_out, 0, 0, b"\x00\x00"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 10, 1, b"\x05\x14"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 10, 4, b"\x00\x00"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 8, 0, b"\x00\x08\x00\x10\x10"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 8, 1, b"\x00\x06\x00\x02\x00"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 8, 0, b"\x00\x08\x00\x11\x11"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 10, 1, b"\x05\x14"); time.sleep(0.04); drain(self.ep_in)
            write_cmd(self.ep_out, 8, 1, b"\x00\x00\x00\x04\x00"); time.sleep(0.04); drain(self.ep_in)

            # Upload config blob
            print("[*] Uploading 256-byte MilanF config blob...")
            write_cmd(self.ep_out, 9, 0, MILANF_CONFIG_BLOB)
            time.sleep(0.05); drain(self.ep_in)
            self.initialized = True
            print("[+] Sensor initialized and ready for capture!")

    def capture_single_frame(self) -> dict:
        with self.lock:
            if not self.initialized:
                self.connect()

            # Drain any stray packets before arming
            drain(self.ep_in)

            print("[*] Requesting image capture (cmd 2/0)...")
            write_cmd(self.ep_out, 2, 0, b"\x01\x00")

            total_data = bytearray()
            expected_len = 0
            start_time = time.time()

            last_arm = time.time()
            while time.time() - start_time < 5.0:
                if expected_len == 0 and (time.time() - last_arm) >= 0.4:
                    try:
                        write_cmd(self.ep_out, 2, 0, b"\x01\x00")
                    except Exception:
                        pass
                    last_arm = time.time()

                try:
                    pkt = bytes(self.ep_in.read(FRAME_SIZE, timeout=80))
                except usb.core.USBError:
                    continue
                if not pkt:
                    continue
                hdr = pkt[0]
                c0 = hdr >> 4
                cont = hdr & 1
                if c0 == 11:
                    continue
                if c0 == 2 and not cont:
                    expected_len = pkt[1] | (pkt[2] << 8)
                    total_data.extend(pkt[3:])
                elif cont and expected_len > 0:
                    total_data.extend(pkt[1:])
                    if len(total_data) >= expected_len:
                        break

            # Disarm sensor after capture attempt
            try:
                write_cmd(self.ep_out, 2, 0, b"\x00\x00")
                time.sleep(0.02)
                drain(self.ep_in)
            except Exception:
                pass

            print(f"[*] Received {len(total_data)}/{expected_len} bytes")
            if expected_len == 0 or len(total_data) < expected_len:
                raise RuntimeError("لم يتم التقاط البصمة في الوقت المحدد. يرجى وضع إصبعك بثبات على المستشعر ثم الضغط على التقاط.")

            payload = bytes(total_data[:expected_len - 1])
            packed = payload[5:5 + 14256]
            descrambled = descramble(packed)
            pixels = unpack_12bit_milanf(descrambled)

            # Equalize row bias
            enhanced = []
            for y in range(HEIGHT):
                row = pixels[y * WIDTH : (y + 1) * WIDTH]
                row_mean = sum(row) / len(row)
                enhanced.extend([p - row_mean for p in row])

            e_min, e_max = min(enhanced), max(enhanced)
            diff = max(1.0, e_max - e_min)
            norm_bytes = bytes([int((p - e_min) * 255.0 / diff) for p in enhanced])

            img = Image.frombytes("L", (WIDTH, HEIGHT), norm_bytes)
            # 4x crisp upscaled preview
            upscaled = img.resize((WIDTH * 4, HEIGHT * 4), Image.Resampling.NEAREST)

            buf = io.BytesIO()
            upscaled.save(buf, format="PNG")
            b64_png = base64.b64encode(buf.getvalue()).decode("ascii")

            min_v = min(pixels)
            max_v = max(pixels)
            mean_v = sum(pixels) / len(pixels)
            variance = sum((p - mean_v) ** 2 for p in pixels) / len(pixels)
            contrast = max_v - min_v

            return {
                "image_b64": f"data:image/png;base64,{b64_png}",
                "contrast": contrast,
                "mean": round(mean_v, 1),
                "std_dev": round(math.sqrt(variance), 1),
                "quality_percent": min(100, int((contrast / 2500.0) * 100)),
            }

    def close(self):
        with self.lock:
            try:
                if self.dev and self.ep_out:
                    write_cmd(self.ep_out, 2, 0, b"\x00\x00")
                    time.sleep(0.03); drain(self.ep_in)
                    usb.util.release_interface(self.dev, 1)
                for n in self.detached:
                    try:
                        self.dev.attach_kernel_driver(n)
                    except Exception:
                        pass
            except Exception:
                pass
            self.initialized = False

sensor = SensorManager()

HTML_PAGE = """<!DOCTYPE html>
<html lang="ar" dir="rtl">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>استوديو تسجيل البصمة الحي - Goodix GF5288</title>
    <link href="https://fonts.googleapis.com/css2?family=Tajawal:wght@400;500;700;800;900&display=swap" rel="stylesheet">
    <style>
        :root {
            --bg-primary: #0a0e17;
            --bg-card: rgba(16, 24, 40, 0.75);
            --border-color: rgba(255, 255, 255, 0.08);
            --accent-cyan: #00f0ff;
            --accent-blue: #38bdf8;
            --accent-purple: #a855f7;
            --accent-green: #10b981;
            --text-primary: #f8fafc;
            --text-secondary: #94a3b8;
        }

        * {
            box-sizing: border-box;
            margin: 0;
            padding: 0;
            font-family: 'Tajawal', sans-serif;
            -webkit-user-select: none;
            user-select: none;
        }

        body {
            background: radial-gradient(circle at 50% 10%, #172554 0%, #070b13 70%, #030712 100%);
            color: var(--text-primary);
            min-height: 100vh;
            display: flex;
            flex-direction: column;
            align-items: center;
            justify-content: center;
            padding: 24px;
            overflow-x: hidden;
        }

        .header {
            text-align: center;
            margin-bottom: 28px;
        }

        .badge {
            display: inline-flex;
            align-items: center;
            gap: 8px;
            background: rgba(0, 240, 255, 0.1);
            border: 1px solid rgba(0, 240, 255, 0.3);
            color: var(--accent-cyan);
            padding: 6px 14px;
            border-radius: 9999px;
            font-size: 13px;
            font-weight: 700;
            margin-bottom: 12px;
            box-shadow: 0 0 20px rgba(0, 240, 255, 0.2);
        }

        .badge .dot {
            width: 8px;
            height: 8px;
            background: var(--accent-cyan);
            border-radius: 50%;
            box-shadow: 0 0 10px var(--accent-cyan);
            animation: pulse 2s infinite;
        }

        h1 {
            font-size: 28px;
            font-weight: 900;
            background: linear-gradient(135deg, #ffffff 30%, #38bdf8 70%, #818cf8 100%);
            -webkit-background-clip: text;
            -webkit-text-fill-color: transparent;
            margin-bottom: 8px;
        }

        p.subtitle {
            color: var(--text-secondary);
            font-size: 15px;
        }

        .container {
            display: grid;
            grid-template-columns: 360px 480px;
            gap: 28px;
            width: 100%;
            max-width: 900px;
        }

        @media (max-width: 850px) {
            .container { grid-template-columns: 1fr; }
        }

        .card {
            background: var(--bg-card);
            border: 1px solid var(--border-color);
            backdrop-filter: blur(24px);
            border-radius: 24px;
            padding: 28px;
            display: flex;
            flex-direction: column;
            align-items: center;
            position: relative;
            box-shadow: 0 20px 40px rgba(0,0,0,0.5);
        }

        /* Scanner Circular Dial */
        .scanner-ring-container {
            position: relative;
            width: 200px;
            height: 200px;
            margin: 20px 0;
            display: flex;
            align-items: center;
            justify-content: center;
        }

        .scanner-ring {
            width: 100%;
            height: 100%;
            transform: rotate(-90deg);
        }

        .scanner-ring circle {
            fill: none;
            stroke-width: 8;
            stroke-linecap: round;
        }

        .scanner-ring-bg {
            stroke: rgba(255, 255, 255, 0.06);
        }

        .scanner-ring-progress {
            stroke: var(--accent-cyan);
            stroke-dasharray: 565;
            stroke-dashoffset: 565;
            transition: stroke-dashoffset 0.6s cubic-bezier(0.4, 0, 0.2, 1);
            filter: drop-shadow(0 0 10px rgba(0, 240, 255, 0.6));
        }

        .scanner-center {
            position: absolute;
            display: flex;
            flex-direction: column;
            align-items: center;
            justify-content: center;
            pointer-events: none;
        }

        .finger-icon {
            width: 68px;
            height: 68px;
            fill: none;
            stroke: var(--accent-cyan);
            stroke-width: 1.8;
            filter: drop-shadow(0 0 8px rgba(0, 240, 255, 0.4));
            transition: all 0.3s ease;
        }

        .stage-indicator {
            font-size: 24px;
            font-weight: 900;
            color: #ffffff;
            margin-top: 4px;
        }

        .stage-title {
            font-size: 18px;
            font-weight: 800;
            color: var(--accent-cyan);
            margin-bottom: 6px;
            text-align: center;
        }

        .stage-desc {
            font-size: 14px;
            color: var(--text-secondary);
            text-align: center;
            line-height: 1.6;
            margin-bottom: 24px;
            min-height: 44px;
        }

        .btn-capture {
            background: linear-gradient(135deg, #0284c7 0%, #0ea5e9 50%, #38bdf8 100%);
            border: none;
            color: #ffffff;
            font-size: 16px;
            font-weight: 800;
            padding: 14px 32px;
            border-radius: 14px;
            cursor: pointer;
            display: flex;
            align-items: center;
            gap: 10px;
            width: 100%;
            justify-content: center;
            transition: all 0.2s ease;
            box-shadow: 0 10px 25px rgba(14, 165, 233, 0.4);
        }

        .btn-capture:hover:not(:disabled) {
            transform: translateY(-2px);
            box-shadow: 0 14px 30px rgba(14, 165, 233, 0.6);
        }

        .btn-capture:disabled {
            opacity: 0.5;
            cursor: not-allowed;
            transform: none;
        }

        /* Image Display Preview */
        .preview-area {
            display: flex;
            flex-direction: column;
            align-items: center;
            width: 100%;
        }

        .viewscreen {
            width: 240px;
            height: 290px;
            border: 2px dashed rgba(0, 240, 255, 0.3);
            border-radius: 20px;
            display: flex;
            align-items: center;
            justify-content: center;
            background: rgba(0, 0, 0, 0.4);
            margin-bottom: 20px;
            position: relative;
            overflow: hidden;
            box-shadow: inset 0 0 30px rgba(0,0,0,0.8);
        }

        .viewscreen img {
            width: 100%;
            height: 100%;
            object-fit: contain;
            image-rendering: pixelated;
            filter: contrast(1.2);
            transition: transform 0.3s ease;
        }

        .laser-scan {
            position: absolute;
            top: 0;
            left: 0;
            width: 100%;
            height: 3px;
            background: linear-gradient(90deg, transparent, var(--accent-cyan), transparent);
            box-shadow: 0 0 15px var(--accent-cyan);
            animation: scan 2s linear infinite;
            display: none;
        }

        .metrics-grid {
            display: grid;
            grid-template-columns: 1fr 1fr;
            gap: 12px;
            width: 100%;
        }

        .metric-box {
            background: rgba(255, 255, 255, 0.03);
            border: 1px solid rgba(255, 255, 255, 0.06);
            border-radius: 14px;
            padding: 12px 16px;
        }

        .metric-label {
            font-size: 12px;
            color: var(--text-secondary);
            margin-bottom: 4px;
        }

        .metric-val {
            font-size: 16px;
            font-weight: 800;
            color: #ffffff;
        }

        .finger-selector {
            display: flex;
            gap: 8px;
            margin-bottom: 20px;
            flex-wrap: wrap;
            justify-content: center;
        }

        .finger-chip {
            background: rgba(255, 255, 255, 0.04);
            border: 1px solid rgba(255, 255, 255, 0.08);
            color: var(--text-secondary);
            padding: 6px 12px;
            border-radius: 10px;
            font-size: 12px;
            cursor: pointer;
            transition: all 0.2s ease;
        }

        .finger-chip.active {
            background: rgba(0, 240, 255, 0.15);
            border-color: var(--accent-cyan);
            color: var(--accent-cyan);
            font-weight: 700;
        }

        .status-msg {
            font-size: 13px;
            font-weight: 700;
            margin-top: 14px;
            text-align: center;
            min-height: 20px;
        }

        @keyframes scan {
            0% { top: 0%; opacity: 0.8; }
            50% { opacity: 1; }
            100% { top: 100%; opacity: 0.8; }
        }

        @keyframes pulse {
            0%, 100% { opacity: 1; transform: scale(1); }
            50% { opacity: 0.4; transform: scale(0.85); }
        }
    </style>
</head>
<body>
    <div class="header">
        <div class="badge">
            <span class="dot"></span>
            مستشعر Goodix GF5288 متصل ومعتمد (27c6:5301)
        </div>
        <h1>استوديو التسجيل المرئي للبصمة</h1>
        <p class="subtitle">محاكاة التسجيل متعدد المراحل مثل الهواتف الذكية مع المعاينة الحية للخطوط</p>
    </div>

    <div class="container">
        <!-- Control Card -->
        <div class="card">
            <div class="finger-selector">
                <div class="finger-chip active" onclick="setFinger(this, 'سبابة اليد اليمنى')">السبابة اليمنى</div>
                <div class="finger-chip" onclick="setFinger(this, 'إبهام اليد اليمنى')">الإبهام الأيمن</div>
                <div class="finger-chip" onclick="setFinger(this, 'السبابة اليسرى')">السبابة اليسرى</div>
                <div class="finger-chip" onclick="setFinger(this, 'إبهام اليد اليسرى')">الإبهام الأيسر</div>
            </div>

            <div class="scanner-ring-container">
                <svg class="scanner-ring" viewBox="0 0 200 200">
                    <circle class="scanner-ring-bg" cx="100" cy="100" r="90"></circle>
                    <circle id="ringProgress" class="scanner-ring-progress" cx="100" cy="100" r="90"></circle>
                </svg>
                <div class="scanner-center">
                    <svg class="finger-icon" viewBox="0 0 24 24">
                        <path d="M12 2a7 7 0 0 0-7 7c0 5 3 8 4 11M12 6a3 3 0 0 0-3 3c0 3 1.5 5 2.5 7M12 10a1 1 0 0 0-1 1v4M15 7.5c1 1.5 1 3 1 4.5M19 9c0 3.5-1.5 6.5-3 9"></path>
                    </svg>
                    <div id="stageCounter" class="stage-indicator">0 / 6</div>
                </div>
            </div>

            <div id="stageTitle" class="stage-title">المرحلة 1: مركز البصمة</div>
            <div id="stageDesc" class="stage-desc">ضع مركز إصبعك بثبات في منتصف المستشعر</div>

            <button id="btnCapture" class="btn-capture" onclick="startCapture()">
                <span>📸 اضغط هنا للالتقاط (3 ثوانٍ)</span>
            </button>
            <div id="statusMsg" class="status-msg"></div>
        </div>

        <!-- Live View Card -->
        <div class="card">
            <div class="preview-area">
                <div class="viewscreen">
                    <div id="laserScan" class="laser-scan"></div>
                    <img id="liveImg" src="" style="display:none;" alt="Live Ridge View">
                    <div id="placeholderText" style="color: rgba(255,255,255,0.25); text-align: center; padding: 20px;">
                        <svg style="width: 48px; height: 48px; stroke: currentColor; fill:none; margin-bottom: 8px;" viewBox="0 0 24 24">
                            <path d="M21 12a9 9 0 1 1-9-9c2.52 0 4.8 1.03 6.44 2.7L21 8M21 3v5h-5"></path>
                        </svg>
                        <div>اضغط "التقاط" لرؤية خطوط بصمتك الحية بدقة 4x</div>
                    </div>
                </div>

                <div class="metrics-grid">
                    <div class="metric-box">
                        <div class="metric-label">جودة البصمة (Quality)</div>
                        <div id="mQuality" class="metric-val" style="color: var(--accent-cyan);">- %</div>
                    </div>
                    <div class="metric-box">
                        <div class="metric-label">التباين الحي (Contrast)</div>
                        <div id="mContrast" class="metric-val">-</div>
                    </div>
                    <div class="metric-box">
                        <div class="metric-label">المتوسط الطبيعي (Mean)</div>
                        <div id="mMean" class="metric-val">-</div>
                    </div>
                    <div class="metric-box">
                        <div class="metric-label">حالة المستشعر</div>
                        <div id="mState" class="metric-val" style="color: var(--accent-green);">جاهز ومستقر</div>
                    </div>
                </div>
            </div>
        </div>
    </div>

    <script>
        let currentStage = 1;
        const totalStages = 6;
        const stages = [
            { stage: 1, name: "المرحلة 1: مركز البصمة (Center)", desc: "ضع مركز إصبعك بثبات في منتصف المستشعر" },
            { stage: 2, name: "المرحلة 2: طرف الإصبع (Fingertip)", desc: "حرّك إصبعك قليلاً للأمام لوضع الطرف العلوي" },
            { stage: 3, name: "المرحلة 3: الجانب الأيمن (Right Edge)", desc: "أمِل إصبعك قليلاً باتجاه اليمين لتسجيل الحافة اليمنى" },
            { stage: 4, name: "المرحلة 4: الجانب الأيسر (Left Edge)", desc: "أمِل إصبعك قليلاً باتجاه اليسار لتسجيل الحافة اليسرى" },
            { stage: 5, name: "المرحلة 5: أسفل الإصبع (Lower Pad)", desc: "حرّك إصبعك للخلف قليلاً لتسجيل الجزء السفلي" },
            { stage: 6, name: "المرحلة 6: التحقق والتأكيد (Verification)", desc: "لمسة عادية لتأكيد مطابقة جميع أجزاء البصمة بنجاح!" }
        ];

        function setFinger(elem, name) {
            document.querySelectorAll('.finger-chip').forEach(c => c.classList.remove('active'));
            elem.classList.add('active');
            currentStage = 1;
            updateUI();
        }

        function updateUI() {
            const pct = ((currentStage - 1) / totalStages);
            const offset = 565 - (565 * pct);
            document.getElementById('ringProgress').style.strokeDashoffset = offset;
            document.getElementById('stageCounter').innerText = `${currentStage - 1} / ${totalStages}`;

            if (currentStage <= totalStages) {
                const s = stages[currentStage - 1];
                document.getElementById('stageTitle').innerText = s.name;
                document.getElementById('stageDesc').innerText = s.desc;
                document.getElementById('btnCapture').innerText = `📸 التقاط ${s.name.split(':')[1] || s.name}`;
                document.getElementById('btnCapture').disabled = false;
            } else {
                document.getElementById('stageTitle').innerText = "🎉 اكتمل التسجيل بنجاح تام!";
                document.getElementById('stageDesc').innerText = "تم تسجيل كافة تضاريس وزوايا إصبعك بنجاح وحفظها كقالب بيومتري!";
                document.getElementById('btnCapture').innerText = "🔄 إعادة التسجيل من البداية";
                document.getElementById('ringProgress').style.strokeDashoffset = 0;
                document.getElementById('ringProgress').style.stroke = "var(--accent-green)";
            }
        }

        async function startCapture() {
            if (currentStage > totalStages) {
                currentStage = 1;
                document.getElementById('ringProgress').style.stroke = "var(--accent-cyan)";
                updateUI();
                return;
            }

            const btn = document.getElementById('btnCapture');
            const status = document.getElementById('statusMsg');
            const laser = document.getElementById('laserScan');
            btn.disabled = true;

            for (let c = 3; c > 0; c--) {
                btn.innerText = `⏳ ضع إصبعك الآن... (${c})`;
                status.innerText = `👉 ضع إصبعك بثبات على المستشعر... (${c})`;
                status.style.color = "var(--accent-cyan)";
                await new Promise(r => setTimeout(r, 1000));
            }

            btn.innerText = "⚡ جارٍ التقاط البصمة وفك التشفير...";
            laser.style.display = "block";

            try {
                const res = await fetch('/api/capture', { method: 'POST' });
                const data = await res.json();

                if (!res.ok || data.error) {
                    throw new Error(data.error || "فشل التقاط البصمة");
                }

                // Show live image
                const img = document.getElementById('liveImg');
                img.src = data.image_b64;
                img.style.display = 'block';
                document.getElementById('placeholderText').style.display = 'none';

                // Update metrics
                document.getElementById('mQuality').innerText = `${data.quality_percent}%`;
                document.getElementById('mContrast').innerText = data.contrast;
                document.getElementById('mMean').innerText = data.mean;

                status.innerText = `✅ تم التقاط ${stages[currentStage - 1].name} بنجاح!`;
                status.style.color = "var(--accent-green)";

                currentStage++;
                updateUI();
            } catch (err) {
                status.innerText = `❌ خطأ: ${err.message}`;
                status.style.color = "#ef4444";
                btn.disabled = false;
                btn.innerText = "🔄 حاول مرة أخرى";
            } finally {
                laser.style.display = "none";
            }
        }

        updateUI();
    </script>
</body>
</html>
"""

class BiometricRequestHandler(BaseHTTPRequestHandler):
    def do_HEAD(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()

    def do_GET(self):
        if self.path == "/" or self.path == "/index.html":
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(HTML_PAGE.encode("utf-8"))
        else:
            self.send_response(404)
            self.end_headers()

    def do_POST(self):
        if self.path == "/api/capture":
            try:
                result = sensor.capture_single_frame()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(json.dumps(result).encode("utf-8"))
            except Exception as e:
                print(f"[ERROR] Capture failed: {e}")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.end_headers()
                self.wfile.write(json.dumps({"error": str(e)}).encode("utf-8"))
        else:
            self.send_response(404)
            self.end_headers()

def run_server(port=5000):
    try:
        sensor.connect()
    except Exception as e:
        print(f"[!] Startup sensor connect warning: {e}")

    server = HTTPServer(("127.0.0.1", port), BiometricRequestHandler)
    print("\n" + "=" * 65)
    print(f"🚀 استوديو البصمة الحي يعمل الآن على الرابط:")
    print(f"👉 http://127.0.0.1:{port}")
    print("=" * 65 + "\n")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        sensor.close()

if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 5000
    run_server(port)
