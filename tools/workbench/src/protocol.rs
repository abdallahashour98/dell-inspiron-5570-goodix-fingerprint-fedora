//! Wire-format helpers for the Goodix "Milan" WBF fingerprint sensor.
//!
//! Everything here is derived from the published protocol notes in
//! `MECHANICS.md`: 64-byte USB frames, a 3-byte command header, a
//! one-byte checksum and a 5-byte image header.

pub const USB_FRAME: usize = 64;
pub const USB_TRANSFER_MAX: usize = 32 * 1024;
pub const CHECKSUM_DISABLED: u8 = 0x88;
pub const IMAGE_HEADER_LEN: usize = 5;

pub const C_BG: egui::Color32 = egui::Color32::from_rgb(11, 15, 21);
pub const C_PANEL: egui::Color32 = egui::Color32::from_rgb(20, 26, 35);
pub const C_PANEL_HI: egui::Color32 = egui::Color32::from_rgb(27, 35, 47);
pub const C_BORDER: egui::Color32 = egui::Color32::from_rgb(44, 56, 73);
pub const C_TEXT: egui::Color32 = egui::Color32::from_rgb(214, 223, 235);
pub const C_MUTED: egui::Color32 = egui::Color32::from_rgb(134, 149, 168);
pub const C_ACCENT: egui::Color32 = egui::Color32::from_rgb(88, 214, 238);
pub const C_GREEN: egui::Color32 = egui::Color32::from_rgb(126, 231, 135);
pub const C_AMBER: egui::Color32 = egui::Color32::from_rgb(242, 204, 96);
pub const C_RED: egui::Color32 = egui::Color32::from_rgb(255, 123, 114);

#[derive(Clone, Copy)]
pub struct Sensor {
    pub chip_id: u16,
    pub driver: &'static str,
    pub width: u16,
    pub height: u16,
    pub slice_w: u16,
    pub slice_h: u16,
    pub frame_bytes: u32,
    pub slice_bytes: u32,
    pub table_word: u16,
}

impl Sensor {
    pub fn label(&self) -> String {
        format!(
            "0x{:04X}  {}  {}x{}",
            self.chip_id, self.driver, self.width, self.height
        )
    }

    pub fn payload_len(&self) -> usize {
        IMAGE_HEADER_LEN + self.width as usize * self.height as usize * 2
    }

    pub fn packet_count(&self) -> usize {
        let data = self.payload_len() + 1; // trailing checksum
        if data <= 61 {
            1
        } else {
            1 + (data - 61).div_ceil(63)
        }
    }
}

/// Sensor table at `0x180038320`, 14-byte stride, seven little-endian u16 words.
pub const SENSORS: [Sensor; 4] = [
    Sensor {
        chip_id: 0x2202,
        driver: "milanF",
        width: 108,
        height: 88,
        slice_w: 108,
        slice_h: 14,
        frame_bytes: 19008,
        slice_bytes: 3024,
        table_word: 14270,
    },
    Sensor {
        chip_id: 0x2207,
        driver: "milanEG",
        width: 176,
        height: 64,
        slice_w: 16,
        slice_h: 64,
        frame_bytes: 22528,
        slice_bytes: 2048,
        table_word: 17966,
    },
    Sensor {
        chip_id: 0x2208,
        driver: "milanEG",
        width: 176,
        height: 54,
        slice_w: 16,
        slice_h: 54,
        frame_bytes: 19008,
        slice_bytes: 1728,
        table_word: 17966,
    },
    Sensor {
        chip_id: 0x2205,
        driver: "milanL",
        width: 132,
        height: 112,
        slice_w: 132,
        slice_h: 24,
        frame_bytes: 29568,
        slice_bytes: 6336,
        table_word: 22190,
    },
];

pub struct Preset {
    pub name: &'static str,
    pub cmd0: u8,
    pub cmd1: u8,
    pub payload: &'static [u8],
    pub note: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "NOP",
        cmd0: 0,
        cmd1: 0,
        payload: &[0x00, 0x00],
        note: "Bus settle / no operation",
    },
    Preset {
        name: "Reset 0x14",
        cmd0: 10,
        cmd1: 1,
        payload: &[0x05, 0x14],
        note: "MCU + fingerprint reset as sent by device_enable",
    },
    Preset {
        name: "Reset 0x32",
        cmd0: 10,
        cmd1: 1,
        payload: &[0x07, 0x32],
        note: "Updater-style reset, mode 7 + 0x32",
    },
    Preset {
        name: "Get version",
        cmd0: 10,
        cmd1: 4,
        payload: &[0x00, 0x00],
        note: "64-byte version reply",
    },
    Preset {
        name: "Write reg 8 = 0x1010",
        cmd0: 8,
        cmd1: 0,
        payload: &[0x00, 0x08, 0x00, 0x10, 0x10],
        note: "Enable sensor rail / init marker",
    },
    Preset {
        name: "Read reg 6  (2 bytes)",
        cmd0: 8,
        cmd1: 1,
        payload: &[0x00, 0x06, 0x00, 0x02, 0x00],
        note: "Read IRQ / status register",
    },
    Preset {
        name: "Write reg 8 = 0x1111",
        cmd0: 8,
        cmd1: 0,
        payload: &[0x00, 0x08, 0x00, 0x11, 0x11],
        note: "Second init marker",
    },
    Preset {
        name: "Read reg 0  (4 bytes)",
        cmd0: 8,
        cmd1: 1,
        payload: &[0x00, 0x00, 0x00, 0x04, 0x00],
        note: "Chip-id read, reply is byte-swapped",
    },
    Preset {
        name: "Image request",
        cmd0: 2,
        cmd1: 0,
        payload: &[0x01, 0x00],
        note: "Ask the sensor for one frame",
    },
    Preset {
        name: "Nav / command 5",
        cmd0: 5,
        cmd1: 0,
        payload: &[0x01, 0x00],
        note: "Capture / navigation control",
    },
    Preset {
        name: "Command 6",
        cmd0: 6,
        cmd1: 0,
        payload: &[0x00, 0x00],
        note: "IRQ notification channel",
    },
    Preset {
        name: "Mode 7 (0x14)",
        cmd0: 7,
        cmd1: 0,
        payload: &[0x14, 0x00],
        note: "Mode 7 selector, payload 0x14",
    },
];

pub fn header_byte(cmd0: u8, cmd1: u8) -> u8 {
    ((cmd0 & 0x1F) << 3 | (cmd1 & 0x07)).wrapping_mul(2)
}

pub fn checksum(header: u8, payload: &[u8]) -> u8 {
    let length = (payload.len() + 1) as u16;
    let mut sum = header as u32 + (length & 0xFF) as u32 + (length >> 8) as u32;
    sum += payload.iter().map(|b| *b as u32).sum::<u32>();
    0xAAu8.wrapping_sub(sum as u8)
}

/// Build the complete sequence of 64-byte USB frames for one command.
pub fn encode_command(cmd0: u8, cmd1: u8, payload: &[u8], checksum_enabled: bool) -> Vec<[u8; USB_FRAME]> {
    let header = header_byte(cmd0, cmd1);
    let length = (payload.len() + 1) as u16;
    let crc = if checksum_enabled {
        checksum(header, payload)
    } else {
        CHECKSUM_DISABLED
    };

    let mut data = payload.to_vec();
    data.push(crc);

    let mut frames = Vec::new();
    let mut offset = 0usize;
    let mut first = true;
    loop {
        let capacity = if first { 61 } else { 63 };
        let take = (data.len() - offset).min(capacity);
        let mut frame = [0u8; USB_FRAME];
        let pos = if first {
            frame[0] = header;
            frame[1] = length as u8;
            frame[2] = (length >> 8) as u8;
            3
        } else {
            frame[0] = header | 1;
            1
        };
        frame[pos..pos + take].copy_from_slice(&data[offset..offset + take]);
        offset += take;
        frames.push(frame);
        first = false;
        if offset >= data.len() {
            break;
        }
    }
    frames
}

#[derive(Clone, Debug)]
pub struct DecodedResponse {
    pub header: u8,
    pub cmd0: u8,
    pub cmd1: u8,
    pub continuation: bool,
    pub length: u16,
    pub payload: Vec<u8>,
    pub checksum: u8,
    pub computed_checksum: u8,
    pub checksum_ok: bool,
    pub ack_only: bool,
    pub packet_count: usize,
    pub trailing_padding: usize,
}

impl DecodedResponse {
    pub fn command_name(&self) -> &'static str {
        command_name(self.cmd0, self.cmd1)
    }
}

/// Reassemble a response from one or more complete 64-byte USB frames.
pub fn decode_frames(frames: &[[u8; USB_FRAME]]) -> Result<DecodedResponse, String> {
    let first = frames.first().ok_or_else(|| "no frames to decode".to_string())?;
    if frames.len() > 1 && first[0] & 1 != 0 {
        return Err("first frame has the continuation bit set".to_string());
    }
    let header = first[0];
    let length = u16::from_le_bytes([first[1], first[2]]);
    if length == 0 {
        return Err("length field is zero".to_string());
    }
    let need = length as usize;

    let mut data = Vec::with_capacity(need);
    data.extend_from_slice(&first[3..]);
    for frame in &frames[1..] {
        if data.len() >= need {
            break;
        }
        data.extend_from_slice(&frame[1..]);
    }
    if data.len() < need {
        return Err(format!(
            "truncated response: have {} of {} payload bytes",
            data.len(),
            need
        ));
    }
    data.truncate(need);

    let received = *data.last().unwrap();
    let payload = data[..need - 1].to_vec();
    let computed = checksum(header, &payload);
    let checksum_ok = header == CHECKSUM_DISABLED || computed == received;
    let total_capacity = 61 + frames.len().saturating_sub(1) * 63;

    Ok(DecodedResponse {
        header,
        cmd0: header >> 4,
        cmd1: (header >> 1) & 0x07,
        continuation: header & 1 != 0,
        length,
        payload,
        checksum: received,
        computed_checksum: computed,
        checksum_ok,
        ack_only: header == CHECKSUM_DISABLED,
        packet_count: frames.len(),
        trailing_padding: total_capacity.saturating_sub(need),
    })
}

pub fn frames_to_hex(frames: &[[u8; USB_FRAME]]) -> String {
    let mut out = String::new();
    for (i, frame) in frames.iter().enumerate() {
        out.push_str(&format!(
            "{:02}  {}\n",
            i,
            frame
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }
    out
}

pub fn compact_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

pub fn frames_from_hex(text: &str) -> Result<Vec<[u8; USB_FRAME]>, String> {
    let bytes = parse_hex(text)?;
    if bytes.is_empty() {
        return Err("no bytes entered".to_string());
    }
    if bytes.len() % USB_FRAME != 0 {
        return Err(format!(
            "{} bytes is not a multiple of the 64-byte USB frame",
            bytes.len()
        ));
    }
    let mut frames = Vec::with_capacity(bytes.len() / USB_FRAME);
    for chunk in bytes.chunks(USB_FRAME) {
        let mut frame = [0u8; USB_FRAME];
        frame.copy_from_slice(chunk);
        frames.push(frame);
    }
    Ok(frames)
}

pub fn parse_hex(text: &str) -> Result<Vec<u8>, String> {
    let cleaned = text.replace("0x", " ").replace("0X", " ");
    let mut bytes = Vec::new();
    for token in cleaned.split(|c: char| {
        c.is_whitespace() || c == ',' || c == ';' || c == ':' || c == '|' || c == '_' || c == '-'
    }) {
        if token.is_empty() {
            continue;
        }
        if !token.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(format!("not a hex byte sequence: {token:?}"));
        }
        if token.len() % 2 != 0 {
            return Err(format!("odd number of hex digits in {token:?}"));
        }
        for i in (0..token.len()).step_by(2) {
            bytes.push(u8::from_str_radix(&token[i..i + 2], 16).unwrap());
        }
    }
    Ok(bytes)
}

pub fn command_name(cmd0: u8, cmd1: u8) -> &'static str {
    match (cmd0, cmd1) {
        (0, 0) => "NOP",
        (2, 0) => "image data",
        (3, _) => "FDT / touch data",
        (4, _) => "navigation data",
        (5, _) => "capture control",
        (6, _) => "IRQ / notification",
        (7, _) => "mode 7",
        (8, 0) => "register write",
        (8, 1) => "register read",
        (8, _) => "register access",
        (10, 1) => "reset",
        (10, 2) => "firmware update",
        (10, 4) => "version",
        _ => "vendor command",
    }
}

pub struct TestResult {
    pub name: String,
    pub pass: bool,
    pub detail: String,
}

fn expect_frame(name: &str, cmd0: u8, cmd1: u8, payload: &[u8], expected: &[u8]) -> TestResult {
    let frames = encode_command(cmd0, cmd1, payload, true);
    let got = &frames[0][..expected.len()];
    TestResult {
        name: name.to_string(),
        pass: got == expected,
        detail: if got == expected {
            compact_hex(expected)
        } else {
            format!("expected {} / got {}", compact_hex(expected), compact_hex(got))
        },
    }
}

pub fn self_tests() -> Vec<TestResult> {
    let mut out = Vec::new();
    out.push(expect_frame(
        "NOP encodes to 00 03 00 00 00 a7",
        0,
        0,
        &[0x00, 0x00],
        &[0x00, 0x03, 0x00, 0x00, 0x00, 0xA7],
    ));
    out.push(expect_frame(
        "Reset 0x14 encodes to a2 03 00 05 14 ec",
        10,
        1,
        &[0x05, 0x14],
        &[0xA2, 0x03, 0x00, 0x05, 0x14, 0xEC],
    ));
    out.push(expect_frame(
        "Reset 0x32 encodes to a2 03 00 07 32 cc",
        10,
        1,
        &[0x07, 0x32],
        &[0xA2, 0x03, 0x00, 0x07, 0x32, 0xCC],
    ));
    out.push(expect_frame(
        "Get version encodes to a8 03 00 00 00 ff",
        10,
        4,
        &[0x00, 0x00],
        &[0xA8, 0x03, 0x00, 0x00, 0x00, 0xFF],
    ));
    out.push(expect_frame(
        "Write reg 8 = 0x1010 encodes to 80 06 00 00 08 00 10 10 fc",
        8,
        0,
        &[0x00, 0x08, 0x00, 0x10, 0x10],
        &[0x80, 0x06, 0x00, 0x00, 0x08, 0x00, 0x10, 0x10, 0xFC],
    ));
    out.push(expect_frame(
        "Read reg 6 (2 bytes) encodes to 82 06 00 00 06 00 02 00 1a",
        8,
        1,
        &[0x00, 0x06, 0x00, 0x02, 0x00],
        &[0x82, 0x06, 0x00, 0x00, 0x06, 0x00, 0x02, 0x00, 0x1A],
    ));
    out.push(expect_frame(
        "Image request encodes to 20 03 00 01 00 86",
        2,
        0,
        &[0x01, 0x00],
        &[0x20, 0x03, 0x00, 0x01, 0x00, 0x86],
    ));

    let payload: Vec<u8> = (0..200).map(|i| (i * 7 + 3) as u8).collect();
    let frames = encode_command(2, 0, &payload, true);
    let roundtrip = decode_frames(&frames);
    out.push(TestResult {
        name: "200-byte payload splits and reassembles".to_string(),
        pass: matches!(&roundtrip, Ok(r) if r.payload == payload && r.checksum_ok && r.packet_count == 4),
        detail: match &roundtrip {
            Ok(r) => format!("{} frames, {} bytes, crc {}", r.packet_count, r.payload.len(), r.checksum),
            Err(e) => e.clone(),
        },
    });

    let mut broken = frames.clone();
    broken[0][6] ^= 0x01;
    let corrupt = decode_frames(&broken);
    out.push(TestResult {
        name: "A flipped payload bit is rejected".to_string(),
        pass: matches!(&corrupt, Ok(r) if !r.checksum_ok),
        detail: match &corrupt {
            Ok(r) => format!("checksum {} vs computed {}", r.checksum, r.computed_checksum),
            Err(e) => e.clone(),
        },
    });

    let frames = encode_command(0, 0, &[0x00, 0x00], false);
    out.push(TestResult {
        name: "Disabled checksum uses 0x88 and keeps length".to_string(),
        pass: frames[0][1] == 3 && frames[0][5] == CHECKSUM_DISABLED,
        detail: format!("len {} checksum {:02x}", frames[0][1], frames[0][5]),
    });

    out
}

/// Deterministic synthetic ridge pattern, returned as 16-bit samples.
pub fn synthetic_pixels(sensor: &Sensor, seed: u64, contrast: f32) -> Vec<u16> {
    let w = sensor.width as usize;
    let h = sensor.height as usize;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let nx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let ny = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            let r = (nx * nx * 1.08 + ny * ny).sqrt();
            let angle = ny.atan2(nx);
            let core = 1.0 - (r * 1.35).min(1.0);
            let sway = 0.38 * (angle * 2.0 + (seed % 11) as f32 * 0.17).sin();
            let ridge = (r * 27.0 + sway + 0.9 * nx * ny * 4.0).sin() * 0.5 + 0.5;
            let oval = smoothstep(1.05, 0.70, r);
            let noise = hash01(x as u32, y as u32, seed);
            let pores = if noise > 0.986 { -0.55 } else { 0.0 };
            let value = 2600.0
                + oval * (6500.0
                    + core * 4200.0
                    + (ridge - 0.5) * contrast * 52000.0
                    + (noise - 0.5) * 5200.0
                    + pores * 21000.0);
            pixels.push(value.clamp(64.0, 65535.0) as u16);
        }
    }
    pixels
}

pub fn pixels_to_image(pixels: &[u16], width: usize, height: usize) -> egui::ColorImage {
    let mut colors = Vec::with_capacity(pixels.len());
    for v in pixels {
        let t = (*v as f32 / 65535.0).clamp(0.0, 1.0);
        let r = (9.0 + t * 142.0) as u8;
        let g = (16.0 + t * 208.0) as u8;
        let b = (26.0 + t * 234.0) as u8;
        colors.push(egui::Color32::from_rgb(r, g, b));
    }
    egui::ColorImage::new([width, height], colors)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash01(x: u32, y: u32, seed: u64) -> f32 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(seed.wrapping_mul(0x1656_67B1_9E37_79F9));
    h ^= h >> 30;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    (h & 0xFFFF) as f32 / 65535.0
}

pub fn synthetic_response(
    sensor: &Sensor,
    seed: u64,
    contrast: f32,
    header: [u8; IMAGE_HEADER_LEN],
) -> (Vec<[u8; USB_FRAME]>, Vec<u16>) {
    let pixels = synthetic_pixels(sensor, seed, contrast);
    let mut payload = Vec::with_capacity(IMAGE_HEADER_LEN + pixels.len() * 2);
    payload.extend_from_slice(&header);
    for p in &pixels {
        payload.extend_from_slice(&p.to_le_bytes());
    }
    (encode_command(2, 0, &payload, true), pixels)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documented_packets_roundtrip() {
        for test in self_tests() {
            assert!(test.pass, "{}: {}", test.name, test.detail);
        }
    }

    #[test]
    fn image_payload_splits_into_expected_packets() {
        let sensor = &SENSORS[1];
        let (frames, pixels) =
            synthetic_response(sensor, 7, 1.0, [0, 0, 0, 0, 0]);
        assert_eq!(pixels.len(), sensor.width as usize * sensor.height as usize);
        assert_eq!(frames.len(), sensor.packet_count());
        let decoded = decode_frames(&frames).expect("valid frame");
        assert!(decoded.checksum_ok);
        assert_eq!(decoded.payload.len(), sensor.payload_len());
    }

    #[test]
    fn hex_parser_accepts_prefixes_and_separators() {
        assert_eq!(parse_hex("0x00, 0x03:00|00_00-a7").unwrap(), vec![0, 3, 0, 0, 0, 0xA7]);
        assert!(parse_hex("0 3").is_err());
    }
}
