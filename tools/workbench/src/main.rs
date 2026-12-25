mod protocol;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;
use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, RichText, Sense,
    Stroke, StrokeKind, TextStyle, Vec2,
};
use protocol::*;

const APP_TITLE: &str = "Goodix WBF // USB Protocol Workbench";
const POC_SOURCE: &str = include_str!("../goodix_poc.py");

fn main() -> eframe::Result {
    let mut screenshot: Option<PathBuf> = None;
    let mut initial_tab = Tab::Overview;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                let path = args
                    .get(i + 1)
                    .cloned()
                    .unwrap_or_else(|| "workbench.png".to_string());
                screenshot = Some(PathBuf::from(path));
                i += 2;
            }
            "--tab" => {
                let name = args.get(i + 1).map(String::as_str).unwrap_or("overview");
                initial_tab = match name {
                    "overview" => Tab::Overview,
                    "report" => Tab::Report,
                    "builder" => Tab::Builder,
                    "init" => Tab::Init,
                    "capture" => Tab::Capture,
                    "poc" => Tab::Poc,
                    other => {
                        eprintln!("unknown tab: {other} (overview, report, builder, init, capture, poc)");
                        Tab::Overview
                    }
                };
                i += 2;
            }
            "--help" | "-h" => {
                println!("{APP_TITLE}");
                println!(
                    "usage: goodix-wbf-workbench [--tab <overview|report|builder|init|capture|poc>] [--screenshot <file.png>]"
                );
                return Ok(());
            }
            other => {
                eprintln!("unknown argument: {other}");
                i += 1;
            }
        }
    }

    #[cfg_attr(not(target_os = "windows"), allow(unused_mut))]
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_inner_size([1460.0, 980.0])
        .with_min_inner_size([1120.0, 760.0])
        .with_position([48.0, 32.0])
        .with_resizable(true)
        .with_active(false);
    #[cfg(target_os = "windows")]
    {
        viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Goodix WBF Workbench",
        options,
        Box::new(move |cc| {
            Ok(Box::new(Workbench::new(
                cc,
                screenshot.clone(),
                initial_tab,
            )))
        }),
    )
}

// ---------------------------------------------------------------------------
// Theme and small widgets
// ---------------------------------------------------------------------------

fn install_style(ctx: &egui::Context) {
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = C_BG;
    style.visuals.window_fill = C_PANEL;
    style.visuals.extreme_bg_color = Color32::from_rgb(7, 10, 15);
    style.visuals.faint_bg_color = Color32::from_rgb(24, 31, 41);
    style.visuals.override_text_color = Some(C_TEXT);
    style.visuals.selection.bg_fill = Color32::from_rgb(28, 78, 93);
    style.visuals.selection.stroke = Stroke::new(1.0, C_ACCENT);
    style.visuals.hyperlink_color = C_ACCENT;
    style.visuals.window_stroke = Stroke::new(1.0, C_BORDER);
    style.visuals.widgets.noninteractive.bg_fill = C_PANEL;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, C_BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, C_TEXT);
    style.visuals.widgets.inactive.bg_fill = C_PANEL_HI;
    style.visuals.widgets.inactive.weak_bg_fill = C_PANEL_HI;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, C_BORDER);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, C_TEXT);
    style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 52, 68);
    style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 52, 68);
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, C_ACCENT);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    style.visuals.widgets.active.bg_fill = Color32::from_rgb(31, 86, 101);
    style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(31, 86, 101);
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0, C_ACCENT);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    for widget in [
        &mut style.visuals.widgets.noninteractive,
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(7);
    }
    style.spacing.item_spacing = Vec2::new(9.0, 7.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    style.spacing.interact_size = Vec2::new(42.0, 24.0);
    style.text_styles.insert(TextStyle::Small, FontId::proportional(11.0));
    style.text_styles.insert(TextStyle::Body, FontId::proportional(13.5));
    style.text_styles.insert(TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Heading, FontId::proportional(21.0));
    style
        .text_styles
        .insert(TextStyle::Monospace, FontId::monospace(12.0));
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_style_of(egui::Theme::Dark, style);
}

fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::new()
        .fill(C_PANEL)
        .stroke(Stroke::new(1.0, C_BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .show(ui, add)
}


fn chip(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            24,
        ))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 80),
        ))
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).monospace().color(color));
        });
}

fn section(ui: &mut egui::Ui, kicker: &str, title: &str) {
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 19.0), Sense::hover());
        ui.painter().rect_filled(rect, 2, C_ACCENT);
        ui.add_space(2.0);
        ui.label(RichText::new(kicker.to_uppercase()).size(9.5).color(C_MUTED));
        ui.label(RichText::new(title).size(18.0).strong().color(C_TEXT));
    });
    ui.add_space(6.0);
}

fn body(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(C_MUTED)).wrap());
}

fn kv(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [172.0, 18.0],
            egui::Label::new(RichText::new(key).size(11.5).color(C_MUTED)),
        );
        ui.add(
            egui::Label::new(RichText::new(value).size(12.0).color(C_TEXT))
                .wrap()
                .selectable(true),
        );
    });
}

fn kv_mono(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [172.0, 18.0],
            egui::Label::new(RichText::new(key).size(11.5).color(C_MUTED)),
        );
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .size(11.5)
                    .monospace()
                    .color(Color32::from_rgb(180, 225, 235)),
            )
            .wrap()
            .selectable(true),
        );
    });
}

fn code_block(ui: &mut egui::Ui, text: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(8, 11, 16))
        .stroke(Stroke::new(1.0, Color32::from_rgb(31, 43, 57)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .monospace()
                        .size(11.5)
                        .color(Color32::from_rgb(173, 220, 231)),
                )
                .wrap()
                .selectable(true),
            );
        });
}

fn bullet(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("›").size(15.0).color(C_ACCENT));
        ui.add(egui::Label::new(RichText::new(text).size(12.5).color(C_TEXT)).wrap());
    });
}

fn status_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            30,
        ))
        .corner_radius(CornerRadius::same(5))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).monospace().color(color));
        });
}

fn stat_card(ui: &mut egui::Ui, value: &str, unit: &str, label: &str, color: Color32) {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(value).size(25.0).strong().monospace().color(color));
            if !unit.is_empty() {
                ui.label(RichText::new(unit).size(10.5).color(C_MUTED));
            }
        });
        ui.add_space(1.0);
        ui.label(RichText::new(label).size(11.0).color(C_MUTED));
    });
}

fn alert_card(ui: &mut egui::Ui, title: &str, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgb(23, 26, 31))
        .stroke(Stroke::new(1.0, Color32::from_rgb(70, 58, 32)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("!").size(14.0).monospace().color(color));
                ui.label(RichText::new(title).size(12.0).strong().color(color));
            });
            ui.add(egui::Label::new(RichText::new(text).size(11.5).color(C_MUTED)).wrap());
        });
}

fn printable(data: &[u8]) -> String {
    data.iter()
        .map(|b| {
            if (32..127).contains(b) {
                *b as char
            } else {
                '.'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Application state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Tab {
    Overview,
    Report,
    Builder,
    Init,
    Capture,
    Poc,
}

const TABS: [(Tab, &str, &str); 6] = [
    (Tab::Overview, "Overview", "device & protocol at a glance"),
    (Tab::Report, "Protocol report", "packets, init, registers, images"),
    (Tab::Builder, "Packet builder", "compose & decode 64-byte frames"),
    (Tab::Init, "Init sequence", "walk the handshake step by step"),
    (Tab::Capture, "Capture & image", "sensor geometry & frame decoding"),
    (Tab::Poc, "Linux PoC", "pyusb source, tests & usage"),
];

struct ScreenshotPlan {
    path: PathBuf,
    requested: bool,
    saved: Arc<AtomicBool>,
}

struct Workbench {
    tab: Tab,
    frame: u64,
    builder: BuilderState,
    init: InitState,
    capture: CaptureState,
    tests: Vec<TestResult>,
    screenshot: Option<ScreenshotPlan>,
}

struct BuilderState {
    selected_preset: usize,
    cmd0: u8,
    cmd1: u8,
    payload_text: String,
    checksum: bool,
    response_text: String,
    response_note: String,
}

struct InitState {
    step: usize,
    running: bool,
    last_tick: f64,
    log: Vec<String>,
    sim_sensor: usize,
}

struct DecodedFrame {
    header: [u8; IMAGE_HEADER_LEN],
    width: usize,
    height: usize,
    pixel_bytes: usize,
    payload_bytes: usize,
    packets: usize,
    checksum_ok: bool,
    pixels: Vec<u16>,
    hex: String,
    frame_bytes: u32,
}

struct CaptureState {
    sensor_idx: usize,
    seed: u32,
    contrast: f32,
    header_text: String,
    header_error: Option<String>,
    decoded: Option<DecodedFrame>,
    texture: Option<egui::TextureHandle>,
    dirty: bool,
    saved_note: Option<String>,
}

struct InitStep {
    title: &'static str,
    detail: &'static str,
    command: Option<(u8, u8, &'static [u8])>,
}

const INIT_STEPS: &[InitStep] = &[
    InitStep {
        title: "Open USB interface",
        detail: "SelectInterfaces 0x1800078F4 discovers the interrupt IN/OUT pipes",
        command: None,
    },
    InitStep {
        title: "Send NOP",
        detail: "Settle the bus, command 0/0",
        command: Some((0, 0, &[0x00, 0x00])),
    },
    InitStep {
        title: "Reset MCU + fingerprint",
        detail: "Command 10/1, payload 05 14 (device_enable reset)",
        command: Some((10, 1, &[0x05, 0x14])),
    },
    InitStep {
        title: "Read firmware version",
        detail: "Command 10/4, expects a 64-byte reply",
        command: Some((10, 4, &[0x00, 0x00])),
    },
    InitStep {
        title: "Select firmware blob",
        detail: "Reply platform 0xF0 -> 31 400 B, 0xF1 -> 24 352 B, 0xF2 -> none",
        command: None,
    },
    InitStep {
        title: "Write register 8 = 0x1010",
        detail: "ChipRegWrite 0x180011AF4, payload {00, 08, 00, 10, 10}",
        command: Some((8, 0, &[0x00, 0x08, 0x00, 0x10, 0x10])),
    },
    InitStep {
        title: "Read register 6 (2 bytes)",
        detail: "ChipRegRead 0x180011950, IRQ / status register",
        command: Some((8, 1, &[0x00, 0x06, 0x00, 0x02, 0x00])),
    },
    InitStep {
        title: "Write register 8 = 0x1111",
        detail: "Second init marker",
        command: Some((8, 0, &[0x00, 0x08, 0x00, 0x11, 0x11])),
    },
    InitStep {
        title: "Second reset",
        detail: "Command 10/1, payload 05 14 (device_enable reset)",
        command: Some((10, 1, &[0x05, 0x14])),
    },
    InitStep {
        title: "Read register 0 (4 bytes)",
        detail: "Reply is byte-swapped inside 16-bit pairs",
        command: Some((8, 1, &[0x00, 0x00, 0x00, 0x04, 0x00])),
    },
    InitStep {
        title: "Resolve chip id",
        detail: "Low three bytes pick milanF / milanEG / milanL and geometry",
        command: None,
    },
    InitStep {
        title: "Engine ready",
        detail: "Capture, navigation and image requests may now be issued",
        command: None,
    },
];

impl Workbench {
    fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        initial_tab: Tab,
    ) -> Self {
        install_style(&cc.egui_ctx);
        let builder = BuilderState {
            selected_preset: 2,
            cmd0: PRESETS[2].cmd0,
            cmd1: PRESETS[2].cmd1,
            payload_text: compact_hex(PRESETS[2].payload),
            checksum: true,
            response_text: frames_to_hex(&simulated_version_reply()),
            response_note: "Simulated version reply · payload is 64 ASCII bytes".to_string(),
        };
        let init = InitState {
            step: 0,
            running: false,
            last_tick: 0.0,
            log: Vec::new(),
            sim_sensor: 1,
        };
        let mut app = Self {
            tab: initial_tab,
            frame: 0,
            builder,
            init,
            capture: CaptureState {
                sensor_idx: 1,
                seed: 2024,
                contrast: 1.0,
                header_text: "00 00 00 00 00".to_string(),
                header_error: None,
                decoded: None,
                texture: None,
                dirty: true,
                saved_note: None,
            },
            tests: protocol::self_tests(),
            screenshot: screenshot.map(|path| ScreenshotPlan {
                path,
                requested: false,
                saved: Arc::new(AtomicBool::new(false)),
            }),
        };
        app.rebuild_capture(&cc.egui_ctx);
        app
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if self.init.running {
            let now = ctx.input(|i| i.time);
            if now - self.init.last_tick >= 0.55 {
                self.init.last_tick = now;
                self.advance_init(now);
            }
            ctx.request_repaint();
        }
    }

    fn advance_init(&mut self, now: f64) {
        let step = self.init.step;
        if step >= INIT_STEPS.len() {
            self.init.running = false;
            return;
        }
        let spec = &INIT_STEPS[step];
        match step {
            0 => self
                .init
                .log
                .push(">> opened interrupt IN/OUT pair (runtime discovered)".to_string()),
            3 => {
                let text = "GF_APP_1.0.3_PACK_01.33.0";
                let mut payload = vec![0u8; 64];
                let bytes = text.as_bytes();
                payload[..bytes.len()].copy_from_slice(bytes);
                self.init
                    .log
                    .push(format!("rx  version  \"{text}\"  · platform 0xF0"));
            }
            4 => self
                .init
                .log
                .push(".. platform 0xF0 -> embedded 31 400-byte blob".to_string()),
            6 => self
                .init
                .log
                .push("rx  reg 6  = 00 00  (no pending IRQ in simulation)".to_string()),
            9 => self
                .init
                .log
                .push("rx  reg 0  = 00 00 07 22  (after pair swap)".to_string()),
            10 => {
                let sensor = SENSORS[self.init.sim_sensor];
                self.init.log.push(format!(
                    ">> chip 0x{:04X} -> {} · {}x{} · {} B/frame",
                    sensor.chip_id, sensor.driver, sensor.width, sensor.height, sensor.frame_bytes
                ));
            }
            11 => self
                .init
                .log
                .push(">> handshake complete, image requests enabled".to_string()),
            _ => {}
        }
        if let Some((cmd0, cmd1, payload)) = spec.command {
            let frames = encode_command(cmd0, cmd1, payload, true);
            let shown = (3 + payload.len() + 1).min(USB_FRAME);
            self.init.log.push(format!(
                "tx  {}  {}",
                format!("cmd {cmd0}/{cmd1}"),
                compact_hex(&frames[0][..shown])
            ));
        }
        self.init.step += 1;
        if self.init.step >= INIT_STEPS.len() {
            self.init.running = false;
            self.init.last_tick = now;
        }
    }

    fn rebuild_capture(&mut self, ctx: &egui::Context) {
        let sensor = SENSORS[self.capture.sensor_idx];
        let (header, error) = match parse_hex(&self.capture.header_text) {
            Ok(bytes) if bytes.len() == IMAGE_HEADER_LEN => {
                let mut header = [0u8; IMAGE_HEADER_LEN];
                header.copy_from_slice(&bytes);
                (header, None)
            }
            Ok(bytes) => (
                [0u8; IMAGE_HEADER_LEN],
                Some(format!(
                    "header needs {} bytes, got {} (using zeros)",
                    IMAGE_HEADER_LEN,
                    bytes.len()
                )),
            ),
            Err(err) => ([0u8; IMAGE_HEADER_LEN], Some(err)),
        };
        self.capture.header_error = error;

        let (frames, pixels) =
            synthetic_response(&sensor, self.capture.seed as u64, self.capture.contrast, header);
        let decoded = decode_frames(&frames);
        let (packets, checksum_ok, payload_bytes, pixel_bytes, pixel_values, hex) = match decoded {
            Ok(response) => {
                let pixel_bytes = response.payload.len().saturating_sub(IMAGE_HEADER_LEN);
                let pixel_values = if pixel_bytes / 2 == pixels.len() {
                    pixels.clone()
                } else {
                    Vec::new()
                };
                let mut first = Vec::new();
                for frame in frames.iter().take(2) {
                    first.extend_from_slice(frame);
                }
                (
                    response.packet_count,
                    response.checksum_ok,
                    response.payload.len(),
                    pixel_bytes,
                    pixel_values,
                    format!("{} …", compact_hex(&first)),
                )
            }
            Err(_) => (frames.len(), false, 0, 0, Vec::new(), String::new()),
        };

        let image = pixels_to_image(
            &pixels,
            sensor.width as usize,
            sensor.height as usize,
        );
        self.capture.texture = Some(ctx.load_texture(
            format!(
                "capture-preview-{}-{}-{}",
                sensor.chip_id, self.capture.seed, self.capture.contrast
            ),
            image,
            egui::TextureOptions::LINEAR,
        ));
        self.capture.decoded = Some(DecodedFrame {
            header,
            width: sensor.width as usize,
            height: sensor.height as usize,
            pixel_bytes,
            payload_bytes,
            packets,
            checksum_ok,
            pixels: pixel_values,
            hex,
            frame_bytes: sensor.frame_bytes,
        });
        self.capture.dirty = false;
    }

    fn save_capture_png(&mut self) -> Result<PathBuf, String> {
        let decoded = self
            .capture
            .decoded
            .as_ref()
            .ok_or_else(|| "no generated frame yet".to_string())?;
        let image = pixels_to_image(&decoded.pixels, decoded.width, decoded.height);
        let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
        for pixel in &image.pixels {
            rgba.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
        }
        let path = PathBuf::from("captured-frame.png");
        image::save_buffer(
            &path,
            &rgba,
            decoded.width as u32,
            decoded.height as u32,
            image::ColorType::Rgba8,
        )
        .map_err(|err| err.to_string())?;
        self.capture.saved_note = Some(format!("saved to {}", path.display()));
        Ok(path)
    }

    fn screenshot_tick(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.screenshot.as_mut() else {
            return;
        };
        let frame = self.frame;
        if frame >= 120 && !plan.requested {
            plan.requested = true;
            let path = plan.path.clone();
            let saved = plan.saved.clone();
            ctx.request_screenshot(move |image| {
                let width = image.size[0];
                let height = image.size[1];
                let mut rgba = Vec::with_capacity(width * height * 4);
                for pixel in &image.pixels {
                    rgba.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), pixel.a()]);
                }
                match image::save_buffer(
                    &path,
                    &rgba,
                    width as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => println!("screenshot written to {}", path.display()),
                    Err(err) => eprintln!("screenshot failed: {err}"),
                }
                saved.store(true, Ordering::SeqCst);
            });
        }
        if plan.requested && (plan.saved.load(Ordering::SeqCst) || frame > 260) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }
}

impl eframe::App for Workbench {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame += 1;
        let ctx = ui.ctx().clone();
        self.tick(&ctx);

        egui::Panel::top("header")
            .exact_size(72.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(14, 19, 26))
                    .inner_margin(Margin::symmetric(22, 10)),
            )
            .show(ui, |ui| self.header(ui));

        egui::Panel::bottom("footer")
            .exact_size(28.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(14, 19, 26))
                    .inner_margin(Margin::symmetric(22, 4)),
            )
            .show(ui, |ui| self.footer(ui));

        egui::Panel::left("nav")
            .exact_size(238.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(16, 21, 29))
                    .inner_margin(Margin::symmetric(12, 14)),
            )
            .show(ui, |ui| self.sidebar(ui));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(C_BG)
                    .inner_margin(Margin {
                        left: 22,
                        right: 22,
                        top: 14,
                        bottom: 10,
                    }),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(self.tab)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        match self.tab {
                            Tab::Overview => self.overview(ui),
                            Tab::Report => self.report(ui),
                            Tab::Builder => self.builder_tab(ui),
                            Tab::Init => self.init_tab(ui),
                            Tab::Capture => self.capture_tab(ui),
                            Tab::Poc => self.poc_tab(ui),
                        }
                        ui.add_space(24.0);
                    });
            });

        self.screenshot_tick(&ctx);
    }
}

// ---------------------------------------------------------------------------
// Chrome: header, footer, sidebar
// ---------------------------------------------------------------------------

impl Workbench {
    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(9), Color32::from_rgb(18, 48, 57));
            painter.circle_stroke(rect.center(), 12.5, Stroke::new(1.5, C_ACCENT));
            painter.circle_stroke(
                rect.center(),
                7.5,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(88, 214, 238, 130)),
            );
            painter.circle_filled(rect.center(), 2.0, C_ACCENT);
            ui.add_space(5.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("GOODIX WBF // USB WORKBENCH")
                        .size(16.5)
                        .strong()
                        .monospace()
                        .color(C_TEXT),
                );
                ui.label(
                    RichText::new("Milan driver · protocol reconstruction & interactive PoC")
                        .size(10.5)
                        .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "3 OPEN UNKNOWNS", C_AMBER);
                chip(ui, "4 SENSORS", C_GREEN);
                chip(ui, "VID 27C6 · PID 5301", C_ACCENT);
                chip(ui, "64 B FRAMES", C_ACCENT);
            });
        });
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
            ui.painter().circle_filled(dot.center(), 3.0, C_GREEN);
            ui.label(
                RichText::new("EVIDENCE-BACKED")
                    .size(9.0)
                    .monospace()
                    .color(C_GREEN),
            );
            ui.label(
                RichText::new("offline analysis · no hardware required")
                    .size(9.5)
                    .color(C_MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("4 sensors · 12 presets · 126 constants · 9 self-tests")
                        .size(9.5)
                        .monospace()
                        .color(C_MUTED),
                );
            });
        });
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.label(
            RichText::new("WORKBENCH")
                .size(9.0)
                .monospace()
                .color(Color32::from_rgb(96, 112, 130)),
        );
        ui.add_space(8.0);
        for (index, (tab, label, subtitle)) in TABS.iter().enumerate() {
            let selected = self.tab == *tab;
            let (rect, response) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::click());
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            let fill = if selected {
                Color32::from_rgb(27, 37, 49)
            } else if response.hovered() {
                Color32::from_rgb(23, 30, 40)
            } else {
                Color32::TRANSPARENT
            };
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(8), fill);
            if selected {
                let bar = egui::Rect::from_min_size(
                    rect.left_top() + Vec2::new(0.0, 9.0),
                    Vec2::new(3.0, 28.0),
                );
                painter.rect_filled(bar, 2, C_ACCENT);
            }
            painter.text(
                egui::pos2(rect.left() + 13.0, rect.center().y - 8.0),
                Align2::LEFT_CENTER,
                format!("{:02}", index + 1),
                FontId::monospace(9.5),
                if selected { C_ACCENT } else { C_MUTED },
            );
            painter.text(
                egui::pos2(rect.left() + 42.0, rect.center().y - 7.0),
                Align2::LEFT_CENTER,
                *label,
                FontId::proportional(13.0),
                if selected { Color32::WHITE } else { C_TEXT },
            );
            painter.text(
                egui::pos2(rect.left() + 42.0, rect.center().y + 9.0),
                Align2::LEFT_CENTER,
                *subtitle,
                FontId::proportional(9.0),
                C_MUTED,
            );
            if response.clicked() {
                self.tab = *tab;
            }
            ui.add_space(2.0);
        }

        ui.add_space(18.0);
        ui.label(
            RichText::new("ANALYSIS SNAPSHOT")
                .size(9.0)
                .monospace()
                .color(Color32::from_rgb(96, 112, 130)),
        );
        ui.add_space(6.0);
        card(ui, |ui| {
            ui.label(
                RichText::new("milanFusb.dll")
                    .size(12.0)
                    .strong()
                    .monospace()
                    .color(C_TEXT),
            );
            ui.label(RichText::new("WDF UMDF + WinUSB filter").size(10.0).color(C_MUTED));
            ui.add_space(6.0);
            mini_stat(ui, "Image base", "0x180000000");
            mini_stat(ui, "Functions mapped", "16");
            mini_stat(ui, "Firmware blobs", "2");
            mini_stat(ui, "Open unknowns", "3");
        });
        ui.add_space(8.0);
        alert_card(
            ui,
            "No live device",
            "All values are reconstructed from static analysis. The pyusb PoC talks to real hardware.",
            C_AMBER,
        );
    }

    fn overview(&mut self, ui: &mut egui::Ui) {
        let mut goto: Option<Tab> = None;
        card(ui, |ui| {
            ui.horizontal(|ui| {
                chip(ui, "USB PROTOCOL", C_ACCENT);
                chip(ui, "WBF / WINUSB", C_ACCENT);
                chip(ui, "READ-ONLY ANALYSIS", C_GREEN);
            });
            ui.add_space(8.0);
            ui.label(
                RichText::new("A fingerprint sensor, decoded down to the packet.")
                    .size(27.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "The Dell package installs a Windows Biometric Framework driver for a Goodix \
                         Milan sensor. milanFusb.dll speaks a compact vendor protocol over a pair of \
                         interrupt endpoints: 64-byte frames, a 0xAA checksum, register reads and \
                         writes, and raw 16-bit image frames. This workbench turns that protocol into \
                         something you can inspect, build and take to Linux.",
                    )
                    .size(13.0)
                    .color(Color32::from_rgb(178, 192, 208)),
                )
                .wrap(),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Open packet builder  →").size(12.5).strong(),
                        )
                        .fill(Color32::from_rgb(31, 86, 101)),
                    )
                    .clicked()
                {
                    goto = Some(Tab::Builder);
                }
                if ui.button("Read protocol report").clicked() {
                    goto = Some(Tab::Report);
                }
                if ui.button("Walk the init handshake").clicked() {
                    goto = Some(Tab::Init);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("0x27C6 : 0x5301")
                            .size(10.0)
                            .monospace()
                            .color(C_MUTED),
                    );
                });
            });
        });

        ui.add_space(12.0);
        ui.columns(4, |columns| {
            stat_card(&mut columns[0], "64", "bytes", "USB frame size", C_ACCENT);
            stat_card(&mut columns[1], "0xAA", "checksum", "one-byte CRC base", C_GREEN);
            stat_card(&mut columns[2], "4", "sensors", "geometry table entries", C_AMBER);
            stat_card(&mut columns[3], "2", "blobs", "embedded firmware images", C_ACCENT);
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "transport", "From descriptors to pixels");
            protocol_diagram(ui);
        });

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], |ui| {
                section(ui, "identity", "What the package installs");
                kv(ui, "Vendor / product", "0x27C6 / 0x5301");
                kv(ui, "Interface", "mi_00 · interrupt IN + OUT");
                kv(ui, "Driver", "milanFusb.dll · WDF UMDF");
                kv(ui, "Lower filter", "WinUSB");
                kv(ui, "Engine", "EngineAdapter.dll · WBF");
                kv(ui, "Device class", "Biometric {53D29EF7-…-EB3A85769359}");
                kv(ui, "Firmware", "platform 0xF0 / 0xF1 · 2 blobs");
                kv_mono(ui, "milanFusb sha256", "2bc48ced…6fc406");
            });
            card(&mut columns[1], |ui| {
                section(ui, "at a glance", "The rules that matter");
                bullet(ui, "Header = ((cmd0 << 3) | cmd1) * 2; the low bit marks a continuation frame.");
                bullet(ui, "Length counts the trailing checksum, so a 2-byte payload says 3.");
                bullet(ui, "Checksum = 0xAA minus header, length bytes and payload; 0x88 disables it.");
                bullet(ui, "A response is valid when the same sum lands exactly on 0xAA.");
                bullet(ui, "Images are 5 header bytes, W×H little-endian 16-bit samples, then one CRC.");
                bullet(ui, "Endpoints are never hardcoded: they are discovered from USB descriptors.");
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "open questions", "Tracked as unknowns, not guessed");
            ui.columns(3, |columns| {
                unknown_card(
                    &mut columns[0],
                    "Endpoint addresses",
                    "Not present in milanFusb.dll or the INF. Requires lsusb -v on the physical device; the PoC discovers them at runtime.",
                );
                unknown_card(
                    &mut columns[1],
                    "5-byte image header",
                    "The driver skips it entirely. Meaning needs a hardware capture or the engine-side parser in EngineAdapter.dll.",
                );
                unknown_card(
                    &mut columns[2],
                    "IsDecrypt / obfuscation",
                    "Registry flag defaults to 1, but no AES key or descrambling routine exists in milanFusb.dll.",
                );
            });
        });

        if let Some(tab) = goto {
            self.tab = tab;
        }
    }

    // -----------------------------------------------------------------------
    // Report tab
    // -----------------------------------------------------------------------
    fn report(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Protocol report")
                        .size(25.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "Every rule below is tied to a function address or to milanFusb.inf; \
                         the same values live in mechanics.json.",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "126 CONSTANTS", C_GREEN);
                chip(ui, "MECHANICS.JSON v1", C_ACCENT);
            });
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section(ui, "packet format", "64-byte frames, one checksum");
            ui.columns(2, |columns| {
                ui_columns_formulas(&mut columns[0]);
                ui_columns_examples(&mut columns[1]);
            });
            ui.add_space(8.0);
            body(
                ui,
                "The driver splits longer payloads itself: the first frame carries 3 header bytes \
                 and 61 data bytes, each following frame carries a continuation byte (header | 1) \
                 and 63 data bytes. UsbSendDataToDevice at 0x180012694 builds, checksums and splits; \
                 send_packet at 0x180011F38 writes each completed frame.",
            );
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "initialization", "The exact handshake from device_enable");
            egui::Grid::new("report_init")
                .num_columns(3)
                .spacing([22.0, 6.0])
                .striped(true)
                .show(ui, |ui| {
                    table_header(ui, "#");
                    table_header(ui, "Action");
                    table_header(ui, "Command / payload");
                    ui.end_row();
                    for (number, action, packet) in [
                        ("1", "NOP, settle the bus", "0/0 · 00 00"),
                        ("2", "Reset MCU + fingerprint", "10/1 · 05 14"),
                        ("3", "Read firmware version", "10/4 · 00 00"),
                        ("4", "Choose firmware blob", "platform F0 / F1 / F2"),
                        ("5", "Write register 8", "8/0 · 00 08 00 10 10"),
                        ("6", "Read register 6 (2 bytes)", "8/1 · 00 06 00 02 00"),
                        ("7", "Write register 8", "8/0 · 00 08 00 11 11"),
                        ("8", "Second reset", "10/1 · 00 14"),
                        ("9", "Read register 0 (4 bytes)", "8/1 · 00 00 00 04 00"),
                        ("10", "Resolve chip id", "low three bytes select the driver"),
                        ("11", "Capture allowed", "mode 2 / command 5 / command 6"),
                    ] {
                        ui.label(RichText::new(number).size(11.0).monospace().color(C_MUTED));
                        ui.label(RichText::new(action).size(11.5).color(C_TEXT));
                        ui.label(
                            RichText::new(packet)
                                .size(11.0)
                                .monospace()
                                .color(C_ACCENT),
                        );
                        ui.end_row();
                    }
                });
            ui.add_space(6.0);
            body(
                ui,
                "device_enable at 0x180014CCC runs this order. The platform byte at the start of the \
                 64-byte version reply selects the firmware blob; a chip-id read then chooses milanF, \
                 milanEG or milanL and its geometry.",
            );
        });

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], |ui| {
                section(ui, "registers", "8/0 write · 8/1 read");
                code_block(
                    ui,
                    "write 8/0\n  payload = 00  addr_lo  addr_hi  data_lo  data_hi\n  reply   = short acknowledgement\n\nread  8/1\n  payload = 00  addr_lo  addr_hi  len_lo  len_hi\n  reply   = value bytes, swapped inside each 16-bit pair\n\nexamples\n  write reg 8 = 0x1010\n    80 06 00 00 08 00 10 10 fc\n  read  reg 6, 2 bytes\n    82 06 00 00 06 00 02 00 1a\n  read  reg 0, 4 bytes\n    82 06 00 00 00 00 04 00 1e",
                );
                ui.add_space(6.0);
                body(
                    ui,
                    "ChipRegWrite 0x180011AF4 and ChipRegRead 0x180011950 implement these. The pair \
                     swap is why a raw reply of 00 00 07 22 represents sensor id 0x2207.",
                );
            });
            card(&mut columns[1], |ui| {
                section(ui, "mode mapping", "gf_set_mode 0x180017BD4");
                egui::Grid::new("report_modes")
                    .num_columns(3)
                    .spacing([18.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        table_header(ui, "Mode");
                        table_header(ui, "Command");
                        table_header(ui, "Payload / role");
                        ui.end_row();
                        for (mode, command, role) in [
                            ("0", "0/0", "milanF mode 0; EG/L have no mode-0 packet"),
                            ("2", "2/0", "{0x01, 0x00} · image mode"),
                            ("3", "3/type", "FDT; payload = FDT base + type 12/13/14"),
                            ("4", "4/0", "FDT base + FDT table"),
                            ("5", "5/0", "{0x01, 0x00} · capture control (milanEG/milanL)"),
                            ("6", "6/0", "{0x00, 0x00} · IRQ channel"),
                            ("7", "7/0", "{0x14, 0x00} · mode 7"),
                        ] {
                            ui.label(RichText::new(mode).size(11.0).monospace().color(C_TEXT));
                            ui.label(
                                RichText::new(command)
                                    .size(11.0)
                                    .monospace()
                                    .color(C_ACCENT),
                            );
                            ui.label(RichText::new(role).size(11.0).color(C_MUTED));
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                body(
                    ui,
                    "The three per-chip functions map the modes: milanEGSetMode \
                     0x18000BDB0, milanFSetMode 0x18000CDE0, milanLSetMode \
                     0x18000DFF0 (verified from the driver).",
                );
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "image framing", "What comes back after an image request");
            ui.columns(2, |columns| {
                columns[0].vertical(|ui| {
                    code_block(
                        ui,
                        "request   cmd 2/0   payload 01 00\n         20 03 00 01 00 86\n\nresponse  payload = 5-byte header\n                    + W * H * 2 little-endian samples\n                    + 1 checksum byte\n\ncopy      callback receives payload + 5\n          and (length - 6) useful bytes\n\nnav       cmd 5, same 5-byte prefix\n         50 03 00 01 00 56",
                    );
                    ui.add_space(6.0);
                    body(
                        ui,
                        "gf_get_oneframe 0x180017544 issues the request; the parser at \
                         0x180012F0C validates and dispatches the reply. The five header bytes are \
                         skipped, not interpreted. Pixels are 16-bit LE containers; the driver does \
                         not shift them, so no narrower effective bit depth is claimed.",
                    );
                });
                columns[1].vertical(|ui| {
                    section(ui, "sensor table", "0x180038320 · 14-byte stride");
                    egui::Grid::new("report_sensors")
                        .num_columns(4)
                        .spacing([14.0, 5.0])
                        .striped(true)
                        .show(ui, |ui| {
                            table_header(ui, "Chip");
                            table_header(ui, "Driver");
                            table_header(ui, "Geometry");
                            table_header(ui, "Frame / slice / word");
                            ui.end_row();
                            for sensor in &SENSORS {
                                ui.label(
                                    RichText::new(format!("0x{:04X}", sensor.chip_id))
                                        .size(10.5)
                                        .monospace()
                                        .color(C_ACCENT),
                                );
                                ui.label(RichText::new(sensor.driver).size(10.5).color(C_TEXT));
                                ui.label(
                                    RichText::new(format!("{}×{}", sensor.width, sensor.height))
                                        .size(10.5)
                                        .monospace()
                                        .color(C_TEXT),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {} / {}",
                                        sensor.frame_bytes, sensor.slice_bytes, sensor.table_word
                                    ))
                                    .size(10.5)
                                    .monospace()
                                    .color(C_MUTED),
                                );
                                ui.end_row();
                            }
                        });
                });
            });
        });

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], |ui| {
                section(ui, "transport", "Frames on the wire");
                kv_mono(ui, "Frame size", "64 bytes");
                kv_mono(ui, "Receive buffer", &format!("{} bytes", USB_TRANSFER_MAX));
                kv_mono(ui, "SelectInterfaces", "0x1800078F4");
                kv_mono(ui, "Read completion", "0x180003010");
                kv_mono(ui, "Send packet", "0x180011F38");
                kv_mono(ui, "Init / enable", "0x180014CCC");
                kv_mono(ui, "Response parser", "0x180012F0C");
                ui.add_space(6.0);
                body(
                    ui,
                    "Endpoints are selected through WDF by pipe type (interrupt), so neither the \
                     INF nor the DLL contains an endpoint address. The receive loop consumes 64-byte \
                     units and tolerates up to 32 KiB per response.",
                );
            });
            card(&mut columns[1], |ui| {
                section(ui, "security", "Flag present, algorithm absent");
                kv(ui, "Registry value", "HKLM\\Software\\Goodix\\FP\\parameter\\IsDecrypt");
                kv(ui, "Default", "1 · read in sub_180011C74");
                kv(ui, "AES / descramble", "not found in milanFusb.dll");
                kv(ui, "Image header", "skipped by the driver");
                ui.add_space(6.0);
                alert_card(
                    ui,
                    "Still unresolved",
                    "Whether the host engine or the sensor applies encryption is an open question. \
                     The app does not invent a cipher: it exposes the raw frame and labels the five \
                     header bytes as unresolved.",
                    C_AMBER,
                );
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "function map", "Addresses in milanFusb.dll");
            egui::Grid::new("report_functions")
                .num_columns(3)
                .spacing([24.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    table_header(ui, "Function");
                    table_header(ui, "Address");
                    table_header(ui, "Role");
                    ui.end_row();
                    for (name, address, role) in [
                        ("UsbSendDataToDevice", "0x180012694", "packet build, CRC, split, retries"),
                        ("device_enable", "0x180014CCC", "full init handshake"),
                        ("data_from_device", "0x180012F0C", "reassembly, CRC, dispatch"),
                        ("gf_set_mode", "0x180017BD4", "mode dispatcher"),
                        ("ChipRegWrite", "0x180011AF4", "command 8/0"),
                        ("ChipRegRead", "0x180011950", "command 8/1 + pair swap"),
                        ("get_version", "0x180011B8C", "command 10/4"),
                        ("gfresetMCUAndfingerprint", "0x180018D4C", "command 10/1"),
                        ("gf_captureFingerdata", "0x18001635C", "capture state machine"),
                        ("gf_get_oneframe", "0x180017544", "image request + copy"),
                        ("SelectInterfaces", "0x1800078F4", "endpoint discovery"),
                        ("EvtUsbReadPipeReadComplete", "0x180003010", "64-byte receive loop"),
                        ("send_packet", "0x180011F38", "one 64-byte write"),
                        ("sensor table", "0x180038320", "geometry records"),
                    ] {
                        ui.label(RichText::new(name).size(10.5).monospace().color(C_TEXT));
                        ui.label(RichText::new(address).size(10.5).monospace().color(C_ACCENT));
                        ui.label(RichText::new(role).size(10.5).color(C_MUTED));
                        ui.end_row();
                    }
                });
        });
    }

    // -----------------------------------------------------------------------
    // Packet builder
    // -----------------------------------------------------------------------
    fn builder_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Packet builder")
                        .size(25.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "Compose a command, inspect the exact 64-byte frames, then decode a response.",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "LIVE CRC", C_GREEN);
                chip(ui, "12 PRESETS", C_ACCENT);
            });
        });
        ui.add_space(12.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(248.0, 420.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.label(
                        RichText::new("COMMAND PRESETS")
                            .size(9.0)
                            .monospace()
                            .color(C_MUTED),
                    );
                    ui.add_space(4.0);
                    for (index, preset) in PRESETS.iter().enumerate() {
                        let selected = self.builder.selected_preset == index;
                        let text = format!("{:02}  {}", index + 1, preset.name);
                        if ui
                            .add_sized(
                                [ui.available_width(), 30.0],
                                egui::Button::new(
                                    RichText::new(text)
                                        .size(11.5)
                                        .monospace()
                                        .color(if selected { Color32::WHITE } else { C_TEXT }),
                                )
                                .fill(if selected {
                                    Color32::from_rgb(31, 86, 101)
                                } else {
                                    Color32::from_rgb(23, 30, 40)
                                })
                                .frame(selected),
                            )
                            .clicked()
                        {
                            self.builder.selected_preset = index;
                            self.builder.cmd0 = preset.cmd0;
                            self.builder.cmd1 = preset.cmd1;
                            self.builder.payload_text = compact_hex(preset.payload);
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "Presets are the verified examples in MECHANICS.md. Editing the fields \
                             does not change the preset list.",
                        )
                        .size(10.0)
                        .color(C_MUTED),
                    );
                },
            );
            ui.add_space(14.0);
            ui.vertical(|ui| {
                card(ui, |ui| {
                    section(ui, "editor", "Command fields");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("cmd0").size(11.0).color(C_MUTED));
                        ui.add(egui::DragValue::new(&mut self.builder.cmd0).range(0..=31));
                        ui.add_space(6.0);
                        ui.label(RichText::new("cmd1").size(11.0).color(C_MUTED));
                        ui.add(egui::DragValue::new(&mut self.builder.cmd1).range(0..=7));
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.builder.checksum, "checksum");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let header = header_byte(self.builder.cmd0, self.builder.cmd1);
                            chip(
                                ui,
                                &format!("header 0x{header:02X} · {}", command_name(self.builder.cmd0, self.builder.cmd1)),
                                C_ACCENT,
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(RichText::new("payload (hex)").size(11.0).color(C_MUTED));
                    ui.add(
                        egui::TextEdit::multiline(&mut self.builder.payload_text)
                            .font(TextStyle::Monospace)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text("00 00"),
                    );
                    if let Some(preset) = PRESETS.get(self.builder.selected_preset) {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("↳ {}", preset.note))
                                .size(10.5)
                                .color(C_MUTED),
                        );
                    }
                });

                ui.add_space(10.0);
                let payload = parse_hex(&self.builder.payload_text);
                let frames = payload
                    .as_ref()
                    .ok()
                    .map(|payload| encode_command(self.builder.cmd0, self.builder.cmd1, payload, self.builder.checksum));
                let mut derived = String::new();
                if let Ok(payload) = &payload {
                    let header = header_byte(self.builder.cmd0, self.builder.cmd1);
                    let crc = if self.builder.checksum {
                        format!("0x{:02X}", checksum(header, payload))
                    } else {
                        "0x88 (disabled)".to_string()
                    };
                    derived.push_str(&format!(
                        "header 0x{header:02X}   length {}   checksum {crc}   frames {}\n",
                        payload.len() + 1,
                        frames.as_ref().map(|f| f.len()).unwrap_or(0)
                    ));
                } else if let Err(err) = &payload {
                    derived.push_str(&format!("payload error: {err}\n"));
                }
                if let Some(frames) = &frames {
                    derived.push_str(&frames_to_hex(frames));
                }
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        section(ui, "frames", "On the wire");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Copy hex").clicked() {
                                if let Some(frames) = &frames {
                                    ui.ctx().copy_text(frames_to_hex(frames));
                                }
                            }
                        });
                    });
                    if derived.is_empty() {
                        body(ui, "Enter a payload to build frames.");
                    } else {
                        code_block(ui, derived.trim_end());
                    }
                });
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "response decoder", "Paste 64-byte frames as hex");
            ui.horizontal(|ui| {
                if ui.button("Sample: version reply").clicked() {
                    self.builder.response_text = frames_to_hex(&simulated_version_reply());
                    self.builder.response_note =
                        "Simulated version reply · 64-byte ASCII payload".to_string();
                }
                if ui.button("Sample: chip-id reply").clicked() {
                    self.builder.response_text = frames_to_hex(&simulated_sensor_reply());
                    self.builder.response_note =
                        "Simulated 8/1 register reply · 4 bytes before pair swap".to_string();
                }
                if ui.button("Clear").clicked() {
                    self.builder.response_text.clear();
                    self.builder.response_note.clear();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&self.builder.response_note).size(10.0).color(C_MUTED));
                });
            });
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(&mut self.builder.response_text)
                    .font(TextStyle::Monospace)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .hint_text("00 03 00 00 00 a7 ..."),
            );
            ui.add_space(8.0);

            match frames_from_hex(&self.builder.response_text)
                .and_then(|frames| decode_frames(&frames).map(|decoded| (frames.len(), decoded)))
            {
                Ok((frames, decoded)) => {
                    ui.horizontal(|ui| {
                        status_badge(
                            ui,
                            if decoded.checksum_ok { "CRC OK" } else { "CRC BAD" },
                            if decoded.checksum_ok { C_GREEN } else { C_RED },
                        );
                        chip(
                            ui,
                            &format!("cmd {}/{} · {}", decoded.cmd0, decoded.cmd1, decoded.command_name()),
                            C_ACCENT,
                        );
                        chip(ui, &format!("{} frame(s)", frames), C_MUTED);
                        chip(ui, &format!("{} payload bytes", decoded.payload.len()), C_MUTED);
                        if decoded.continuation {
                            chip(ui, "continuation", C_AMBER);
                        }
                        if decoded.ack_only {
                            chip(ui, "ack only", C_GREEN);
                        }
                    });
                    ui.add_space(6.0);
                    kv_mono(ui, "header", &format!("0x{:02X}", decoded.header));
                    kv_mono(
                        ui,
                        "length field",
                        &format!("{} (payload + 1)", decoded.length),
                    );
                    kv_mono(
                        ui,
                        "checksum",
                        &format!(
                            "0x{:02X} · computed 0x{:02X} · {}",
                            decoded.checksum,
                            decoded.computed_checksum,
                            if decoded.checksum_ok { "valid" } else { "mismatch" }
                        ),
                    );
                    kv_mono(ui, "payload", &compact_hex(&decoded.payload));
                    if !decoded.payload.is_empty() {
                        kv_mono(ui, "as text", &printable(&decoded.payload));
                    }
                    kv_mono(
                        ui,
                        "trailing padding",
                        &format!("{} zero bytes", decoded.trailing_padding),
                    );
                }
                Err(err) => {
                    alert_card(ui, "Cannot decode", &err, C_RED);
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Init handshake
    // -----------------------------------------------------------------------
    fn init_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Init sequence")
                        .size(25.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "Walk the same order as device_enable. Replies here are simulated, packets are real.",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "12 STEPS", C_ACCENT);
                chip(ui, "SIMULATED REPLIES", C_AMBER);
            });
        });
        ui.add_space(12.0);

        let mut start = false;
        let mut single = false;
        let mut reset = false;
        let now = ui.input(|i| i.time);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("HANDSHAKE RUN")
                            .size(9.0)
                            .monospace()
                            .color(C_MUTED),
                    );
                    ui.label(
                        RichText::new(if self.init.step >= INIT_STEPS.len() {
                            "Complete — engine ready"
                        } else if self.init.running {
                            "Running…"
                        } else if self.init.step == 0 {
                            "Not started"
                        } else {
                            "Paused mid-handshake"
                        })
                        .size(17.0)
                        .strong()
                        .color(if self.init.step >= INIT_STEPS.len() {
                            C_GREEN
                        } else {
                            C_TEXT
                        }),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Reset").clicked() {
                        reset = true;
                    }
                    if ui
                        .add_enabled(
                            !self.init.running && self.init.step < INIT_STEPS.len(),
                            egui::Button::new("Step"),
                        )
                        .clicked()
                    {
                        single = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(if self.init.running {
                                    "Running…"
                                } else {
                                    "Run handshake"
                                })
                                .strong(),
                            )
                            .fill(Color32::from_rgb(31, 86, 101)),
                        )
                        .clicked()
                        && !self.init.running
                    {
                        start = true;
                    }
                });
            });
            ui.add_space(8.0);
            ui.add(
                egui::ProgressBar::new(self.init.step as f32 / INIT_STEPS.len() as f32)
                    .desired_height(10.0)
                    .fill(C_ACCENT)
                    .show_percentage(),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Simulated chip").size(11.0).color(C_MUTED));
                let before = self.init.sim_sensor;
                egui::ComboBox::from_id_salt("sim_sensor")
                    .selected_text(SENSORS[self.init.sim_sensor].label())
                    .show_ui(ui, |ui| {
                        for (index, sensor) in SENSORS.iter().enumerate() {
                            ui.selectable_value(&mut self.init.sim_sensor, index, sensor.label());
                        }
                    });
                if before != self.init.sim_sensor {
                    self.init.step = 0;
                    self.init.running = false;
                    self.init.log.clear();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("only affects the simulation")
                            .size(10.0)
                            .color(C_MUTED),
                    );
                });
            });
        });
        if reset {
            self.init.step = 0;
            self.init.running = false;
            self.init.log.clear();
        }
        if start {
            self.init.step = 0;
            self.init.log.clear();
            self.init.running = true;
            self.init.last_tick = now;
        }
        if single {
            self.init.last_tick = now;
            self.advance_init(now);
        }

        ui.add_space(12.0);
        card(ui, |ui| {
            section(ui, "steps", "Packet by packet");
            egui::Grid::new("init_steps")
                .num_columns(5)
                .spacing([16.0, 7.0])
                .striped(true)
                .show(ui, |ui| {
                    table_header(ui, "");
                    table_header(ui, "#");
                    table_header(ui, "Action");
                    table_header(ui, "Packet payload");
                    table_header(ui, "State");
                    ui.end_row();
                    for (index, step) in INIT_STEPS.iter().enumerate() {
                        let (marker, marker_color) = if index < self.init.step {
                            ("✓", C_GREEN)
                        } else if index == self.init.step {
                            if self.init.running {
                                ("▶", C_ACCENT)
                            } else {
                                ("›", C_AMBER)
                            }
                        } else {
                            ("·", Color32::from_rgb(78, 92, 108))
                        };
                        ui.label(RichText::new(marker).size(12.0).monospace().color(marker_color));
                        ui.label(
                            RichText::new(format!("{:02}", index + 1))
                                .size(10.0)
                                .monospace()
                                .color(C_MUTED),
                        );
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(step.title)
                                    .size(11.5)
                                    .strong()
                                    .color(if index == self.init.step {
                                        Color32::WHITE
                                    } else {
                                        C_TEXT
                                    }),
                            );
                            ui.label(RichText::new(step.detail).size(9.5).color(C_MUTED));
                        });
                        let packet = step
                            .command
                            .map(|(cmd0, cmd1, payload)| {
                                format!("{cmd0}/{cmd1} · {}", compact_hex(payload))
                            })
                            .unwrap_or_else(|| "—".to_string());
                        ui.label(
                            RichText::new(packet)
                                .size(10.0)
                                .monospace()
                                .color(if step.command.is_some() { C_ACCENT } else { C_MUTED }),
                        );
                        let (state, color) = if index < self.init.step {
                            ("done", C_GREEN)
                        } else if index == self.init.step && self.init.running {
                            ("running", C_ACCENT)
                        } else if index == self.init.step {
                            ("next", C_AMBER)
                        } else {
                            ("waiting", C_MUTED)
                        };
                        status_badge(ui, state, color);
                        ui.end_row();
                    }
                });
        });

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], |ui| {
                section(ui, "packet log", "What the simulation sent");
                if self.init.log.is_empty() {
                    body(ui, "Run the handshake to generate packets.");
                } else {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(8, 11, 16))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(11))
                        .show(ui, |ui| {
                            for line in &self.init.log {
                                let color = if line.starts_with("tx") {
                                    Color32::from_rgb(173, 220, 231)
                                } else if line.starts_with("rx") {
                                    C_GREEN
                                } else if line.starts_with(">>") {
                                    C_ACCENT
                                } else {
                                    C_MUTED
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(line).size(10.5).monospace().color(color),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                }
            });
            let sensor = SENSORS[self.init.sim_sensor];
            card(&mut columns[1], |ui| {
                section(ui, "simulated replies", "Expected values");
                kv_mono(ui, "Version", "GF_APP_1.0.3_PACK_01.33.0");
                kv_mono(ui, "Platform", "0xF0 · 31 400-byte blob");
                kv_mono(ui, "Reg 6", "00 00 · no pending IRQ");
                kv_mono(ui, "Reg 0 raw", "00 00 07 22");
                kv_mono(ui, "After pair swap", "00 00 22 07");
                kv_mono(
                    ui,
                    "Resolved chip",
                    &format!(
                        "0x{:04X} · {} · {}×{}",
                        sensor.chip_id, sensor.driver, sensor.width, sensor.height
                    ),
                );
                kv_mono(
                    ui,
                    "Frame budget",
                    &format!("{} B · {} packets", sensor.frame_bytes, sensor.packet_count()),
                );
                ui.add_space(6.0);
                body(
                    ui,
                    "The version string and register values are illustrative; the packet order and \
                     byte layouts come from device_enable, ChipRegRead and the sensor table.",
                );
            });
        });
    }

    // -----------------------------------------------------------------------
    // Capture and image
    // -----------------------------------------------------------------------
    fn capture_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Capture & image")
                        .size(25.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "Sensor geometry from the table at 0x180038320, with a synthetic ridge frame \
                         wrapped in the real response framing.",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "SYNTHETIC FRAME", C_AMBER);
                chip(ui, "16-BIT LE SAMPLES", C_ACCENT);
            });
        });
        ui.add_space(12.0);

        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(300.0, 260.0),
                Layout::top_down(Align::Min),
                |ui| {
                    card(ui, |ui| {
                        section(ui, "source", "Sensor & pattern");
                        ui.label(RichText::new("Sensor").size(11.0).color(C_MUTED));
                        let before = self.capture.sensor_idx;
                        egui::ComboBox::from_id_salt("capture_sensor")
                            .width(250.0)
                            .selected_text(SENSORS[self.capture.sensor_idx].label())
                            .show_ui(ui, |ui| {
                                for (index, sensor) in SENSORS.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut self.capture.sensor_idx,
                                        index,
                                        sensor.label(),
                                    );
                                }
                            });
                        if before != self.capture.sensor_idx {
                            self.capture.dirty = true;
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("Ridge seed").size(11.0).color(C_MUTED));
                        if ui
                            .add(egui::Slider::new(&mut self.capture.seed, 0..=9999))
                            .changed()
                        {
                            self.capture.dirty = true;
                        }
                        ui.label(RichText::new("Contrast").size(11.0).color(C_MUTED));
                        if ui
                            .add(egui::Slider::new(
                                &mut self.capture.contrast,
                                0.2..=1.8,
                            ))
                            .changed()
                        {
                            self.capture.dirty = true;
                        }
                        ui.add_space(6.0);
                        ui.label(RichText::new("5-byte header (hex)").size(11.0).color(C_MUTED));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut self.capture.header_text)
                                    .font(TextStyle::Monospace)
                                    .desired_width(250.0),
                            )
                            .changed()
                        {
                            self.capture.dirty = true;
                        }
                        if let Some(error) = &self.capture.header_error {
                            ui.label(RichText::new(error).size(9.5).color(C_RED));
                        } else {
                            ui.label(
                                RichText::new("meaning unresolved — the driver skips these bytes")
                                    .size(9.5)
                                    .color(C_MUTED),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("Regenerate").clicked() {
                                self.capture.dirty = true;
                            }
                            if ui.button("Save PNG").clicked() {
                                if let Err(err) = self.save_capture_png() {
                                    self.capture.saved_note = Some(format!("save failed: {err}"));
                                }
                            }
                        });
                        if let Some(note) = &self.capture.saved_note {
                            ui.label(RichText::new(note).size(9.5).color(C_GREEN));
                        }
                    });
                },
            );
            ui.add_space(14.0);
            ui.vertical(|ui| {
                card(ui, |ui| {
                    section(ui, "preview", "Reconstructed sensor frame");
                    if let Some(texture) = &self.capture.texture {
                        if let Some(decoded) = &self.capture.decoded {
                            let max_w = (ui.available_width() - 8.0).min(760.0);
                            let max_h = 390.0;
                            let scale = (max_w / decoded.width as f32)
                                .min(max_h / decoded.height as f32)
                                .max(1.0);
                            let size = Vec2::new(
                                decoded.width as f32 * scale,
                                decoded.height as f32 * scale,
                            );
                            ui.vertical_centered(|ui| {
                                ui.add(
                                    egui::Image::new(egui::load::SizedTexture::new(
                                        texture.id(),
                                        size,
                                    ))
                                    .corner_radius(CornerRadius::same(8))
                                    .bg_fill(Color32::BLACK),
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(format!(
                                        "{}×{} · {} samples · display ×{:.1}",
                                        decoded.width,
                                        decoded.height,
                                        decoded.width * decoded.height,
                                        scale
                                    ))
                                    .size(9.5)
                                    .monospace()
                                    .color(C_MUTED),
                                );
                            });
                        }
                    } else {
                        body(ui, "Generating preview…");
                    }
                });
            });
        });

        if self.capture.dirty {
            let ctx = ui.ctx().clone();
            self.rebuild_capture(&ctx);
        }

        ui.add_space(12.0);
        if let Some(decoded) = &self.capture.decoded {
            card(ui, |ui| {
                section(ui, "response layout", "Same framing as a real image reply");
                frame_layout_bar(
                    ui,
                    &[
                        (IMAGE_HEADER_LEN, "5 B header", C_ACCENT),
                        (decoded.pixel_bytes, "pixel samples", C_GREEN),
                        (1, "1 B CRC", C_AMBER),
                    ],
                );
                ui.add_space(8.0);
                ui.columns(2, |columns| {
                    columns[0].vertical(|ui| {
                        kv_mono(ui, "Header bytes", &compact_hex(&decoded.header));
                        kv_mono(
                            ui,
                            "Payload",
                            &format!("{} bytes", decoded.payload_bytes),
                        );
                        kv_mono(
                            ui,
                            "Pixels",
                            &format!(
                                "{} bytes · {} samples",
                                decoded.pixel_bytes,
                                decoded.pixel_bytes / 2
                            ),
                        );
                        kv_mono(ui, "USB frames", &format!("{} × 64 B", decoded.packets));
                    });
                    columns[1].vertical(|ui| {
                        kv_mono(ui, "Frame bytes", &format!("{} B", decoded.frame_bytes));
                        kv_mono(
                            ui,
                            "Checksum",
                            if decoded.checksum_ok {
                                "valid · sum lands on 0xAA"
                            } else {
                                "invalid"
                            },
                        );
                        kv_mono(
                            ui,
                            "Request",
                            "2/0 · 01 00 · 20 03 00 01 00 86",
                        );
                        kv_mono(
                            ui,
                            "Callback window",
                            "payload + 5 · length − 6",
                        );
                    });
                });
                ui.add_space(8.0);
                ui.label(RichText::new("FIRST FRAMES").size(9.0).monospace().color(C_MUTED));
                code_block(ui, &decoded.hex);
            });
        }

        ui.add_space(12.0);
        ui.columns(2, |columns| {
            card(&mut columns[0], |ui| {
                section(ui, "sensor table", "Geometry and slice sizes");
                egui::Grid::new("capture_table")
                    .num_columns(4)
                    .spacing([14.0, 5.0])
                    .striped(true)
                    .show(ui, |ui| {
                        table_header(ui, "Chip");
                        table_header(ui, "Driver");
                        table_header(ui, "Frame");
                        table_header(ui, "Slice");
                        ui.end_row();
                        for sensor in &SENSORS {
                            ui.label(
                                RichText::new(format!("0x{:04X}", sensor.chip_id))
                                    .size(10.5)
                                    .monospace()
                                    .color(if sensor.chip_id
                                        == SENSORS[self.capture.sensor_idx].chip_id
                                    {
                                        C_ACCENT
                                    } else {
                                        C_TEXT
                                    }),
                            );
                            ui.label(RichText::new(sensor.driver).size(10.5).color(C_TEXT));
                            ui.label(
                                RichText::new(format!(
                                    "{}×{} · {} B",
                                    sensor.width, sensor.height, sensor.frame_bytes
                                ))
                                .size(10.0)
                                .monospace()
                                .color(C_MUTED),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}×{} · {} B",
                                    sensor.slice_w, sensor.slice_h, sensor.slice_bytes
                                ))
                                .size(10.0)
                                .monospace()
                                .color(C_MUTED),
                            );
                            ui.end_row();
                        }
                    });
            });
            card(&mut columns[1], |ui| {
                section(ui, "framing notes", "What is real and what is synthetic");
                bullet(ui, "Layout, checksum and packet count are generated by the same encoder used by the builder.");
                bullet(ui, "The ridge pattern is synthetic; it is not read from a sensor.");
                bullet(ui, "The five header bytes default to zeros because their meaning is unresolved.");
                bullet(ui, "The PGM saved by the Linux PoC keeps the raw 16-bit samples; the PNG here is a preview.");
                ui.add_space(4.0);
                alert_card(
                    ui,
                    "Hardware still required",
                    "For a real frame, connect the sensor and run goodix_poc.py --capture. Geometry can then be checked against the chip-id table.",
                    C_AMBER,
                );
            });
        });
    }

    // -----------------------------------------------------------------------
    // PoC tab
    // -----------------------------------------------------------------------
    fn poc_tab(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Linux PoC")
                        .size(25.0)
                        .strong()
                        .color(Color32::WHITE),
                );
                ui.label(
                    RichText::new(
                        "pyusb implementation of the same wire format, with runtime endpoint discovery.",
                    )
                    .size(12.0)
                    .color(C_MUTED),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                chip(ui, "PYUSB", C_ACCENT);
                chip(ui, "READ-ONLY", C_GREEN);
            });
        });
        ui.add_space(12.0);

        card(ui, |ui| {
            section(ui, "usage", "Run it on the target machine");
            ui.columns(2, |columns| {
                columns[0].vertical(|ui| {
                    code_block(
                        ui,
                        "pip install pyusb\n\n# inspect version and chip id\nsudo python3 goodix_poc.py --info\n\n# request one frame\nsudo python3 goodix_poc.py --capture \\\n    --out frame --timeout 6000\n\n# verbose: show every USB frame\npython3 goodix_poc.py --info --verbose",
                    );
                });
                columns[1].vertical(|ui| {
                    body(
                        ui,
                        "The script discovers the interface with one IN and one OUT endpoint, prefers \
                         interrupt pipes, claims the interface and runs the documented handshake. It \
                         validates every response checksum, prints version and chip id, and can save \
                         the raw frame plus a 16-bit PGM preview and a JSON sidecar.",
                    );
                    ui.add_space(4.0);
                    alert_card(
                        ui,
                        "No firmware writes",
                        "The PoC never calls the updater path (10/2) and does not change sensor configuration. If the device is busy, stop the Windows VM or install the udev rule from the script header.",
                        C_GREEN,
                    );
                });
            });
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section(ui, "protocol self-test", "Encoder and decoder, checked");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Re-run tests").clicked() {
                        self.tests = protocol::self_tests();
                    }
                    let passed = self.tests.iter().filter(|test| test.pass).count();
                    chip(
                        ui,
                        &format!("{passed}/{} PASS", self.tests.len()),
                        if passed == self.tests.len() { C_GREEN } else { C_RED },
                    );
                });
            });
            for test in &self.tests {
                egui::Frame::new()
                    .fill(Color32::from_rgb(17, 23, 30))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            status_badge(
                                ui,
                                if test.pass { "PASS" } else { "FAIL" },
                                if test.pass { C_GREEN } else { C_RED },
                            );
                            ui.label(
                                RichText::new(&test.name)
                                    .size(11.5)
                                    .strong()
                                    .color(C_TEXT),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&test.detail)
                                            .size(10.0)
                                            .monospace()
                                            .color(C_MUTED),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    });
                ui.add_space(2.0);
            }
        });

        ui.add_space(12.0);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                section(ui, "source", "goodix_poc.py");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Copy source").clicked() {
                        ui.ctx().copy_text(POC_SOURCE.to_string());
                    }
                    chip(ui, &format!("{} lines", POC_SOURCE.lines().count()), C_MUTED);
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("poc_source")
                .max_height(520.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(8, 11, 16))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(POC_SOURCE)
                                        .monospace()
                                        .size(10.5)
                                        .color(Color32::from_rgb(173, 220, 231)),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        });
                });
        });
    }
}

// ---------------------------------------------------------------------------
// Shared drawing helpers
// ---------------------------------------------------------------------------

fn mini_stat(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).size(9.5).color(C_MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .size(9.5)
                    .monospace()
                    .color(C_TEXT),
            );
        });
    });
}

fn table_header(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(9.0)
            .monospace()
            .color(C_MUTED),
    );
}

fn unknown_card(ui: &mut egui::Ui, title: &str, text: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(22, 27, 34))
        .stroke(Stroke::new(1.0, Color32::from_rgb(61, 55, 37)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("?").size(14.0).monospace().color(C_AMBER));
                ui.label(RichText::new(title).size(11.5).strong().color(C_TEXT));
            });
            ui.add(
                egui::Label::new(RichText::new(text).size(10.5).color(C_MUTED)).wrap(),
            );
        });
}

fn ui_columns_formulas(ui: &mut egui::Ui) {
    code_block(
        ui,
        "header    = ((cmd0 << 3) | cmd1) * 2\nlength    = payload_len + 1\nchecksum  = 0xAA - (header\n            + len_lo + len_hi\n            + sum(payload)) & 0xFF\ndisabled  = 0x88\nvalid     = (header + len_lo + len_hi\n            + sum(payload)) & 0xFF == 0xAA\n\ncmd0 = header >> 4\ncmd1 = (header >> 1) & 7\ncontinuation = header & 1",
    );
}

fn ui_columns_examples(ui: &mut egui::Ui) {
    code_block(
        ui,
        "NOP                 00 03 00 00 00 a7\nRESET {05,14}       a2 03 00 05 14 ec\nRESET {07,32}       a2 03 00 07 32 cc\nGET VERSION         a8 03 00 00 00 ff\nWRITE REG8=0x1010   80 06 00 00 08 00 10 10 fc\nREAD  REG6 len=2    82 06 00 00 06 00 02 00 1a\nWRITE REG8=0x1111   80 06 00 00 08 00 11 11 fa\nREAD  REG0 len=4    82 06 00 00 00 00 04 00 1e\nIMAGE REQUEST       20 03 00 01 00 86\nIRQ POLL            70 03 00 14 00 23\nCMD 6/0             60 03 00 00 00 47\nCMD 5/0             50 03 00 01 00 56",
    );
}

fn protocol_diagram(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 142.0),
        Sense::hover(),
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), Color32::from_rgb(15, 20, 27));
    let nodes = [
        ("USB descriptors", "VID 27C6 · PID 5301", "mi_00 · biometric"),
        ("SelectInterfaces", "0x1800078F4", "interrupt IN + OUT"),
        ("64-byte frames", "checksum 0xAA", "cmd · len · payload · crc"),
        ("Reassembly", "0x180012F0C", "continuation + CRC check"),
        ("WBF engine", "EngineAdapter.dll", "image / nav / IRQ"),
    ];
    let gap = 18.0;
    let label_h = 18.0;
    let available = rect.width() - 28.0;
    let node_w = (available - gap * (nodes.len() as f32 - 1.0)) / nodes.len() as f32;
    let mut x = rect.left() + 14.0;
    let center_y = rect.center().y + 2.0;
    for (index, (title, line1, line2)) in nodes.iter().enumerate() {
        let node = egui::Rect::from_center_size(
            egui::pos2(x + node_w / 2.0, center_y),
            Vec2::new(node_w, 92.0),
        );
        painter.rect_filled(node, CornerRadius::same(7), Color32::from_rgb(23, 31, 41));
        painter.rect_stroke(
            node,
            CornerRadius::same(7),
            Stroke::new(1.0, Color32::from_rgb(48, 63, 80)),
            StrokeKind::Inside,
        );
        painter.rect_filled(
            egui::Rect::from_min_size(node.min, Vec2::new(node.width(), 3.0)),
            CornerRadius {
                nw: 7,
                ne: 7,
                sw: 0,
                se: 0,
            },
            if index == 4 { C_GREEN } else { C_ACCENT },
        );
        painter.text(
            egui::pos2(node.center().x, node.top() + 27.0),
            Align2::CENTER_CENTER,
            *title,
            FontId::proportional(11.5),
            Color32::WHITE,
        );
        painter.text(
            egui::pos2(node.center().x, node.top() + 51.0 + label_h / 2.0),
            Align2::CENTER_CENTER,
            *line1,
            FontId::monospace(9.5),
            C_ACCENT,
        );
        painter.text(
            egui::pos2(node.center().x, node.top() + 70.0),
            Align2::CENTER_CENTER,
            *line2,
            FontId::proportional(8.5),
            C_MUTED,
        );
        if index + 1 < nodes.len() {
            let start = egui::pos2(node.right() + 3.0, center_y);
            let end = egui::pos2(node.right() + gap - 3.0, center_y);
            painter.line_segment([start, end], Stroke::new(1.2, C_ACCENT));
            painter.arrow(end, Vec2::new(-5.0, 0.0), Stroke::new(1.2, C_ACCENT));
        }
        x += node_w + gap;
    }
}

fn frame_layout_bar(ui: &mut egui::Ui, segments: &[(usize, &str, Color32)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
    let gap = 5.0;
    let usable = rect.width() - gap * (segments.len().saturating_sub(1)) as f32;
    let total: usize = segments.iter().map(|(size, _, _)| *size).sum();
    if total == 0 {
        return;
    }
    let painter = ui.painter();
    let mut x = rect.left();
    let max_pixel_width = usable * 0.80;
    let mut scale = usable / total as f32;
    if let Some((pixels, _, _)) = segments.iter().find(|(size, _, _)| *size > 10) {
        let raw = *pixels as f32 * scale;
        if raw > max_pixel_width {
            scale = max_pixel_width / *pixels as f32;
        }
    }
    for (index, (size, label, color)) in segments.iter().enumerate() {
        let width = ((*size as f32 * scale).max(34.0)).min(usable);
        let segment = egui::Rect::from_min_size(
            egui::pos2(x, rect.top() + 4.0),
            Vec2::new(width - 1.0, 26.0),
        );
        painter.rect_filled(
            segment,
            CornerRadius::same(5),
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 45),
        );
        painter.rect_stroke(
            segment,
            CornerRadius::same(5),
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 130)),
            StrokeKind::Inside,
        );
        let text = if *size > 1 {
            format!("{label} · {size} B")
        } else {
            label.to_string()
        };
        painter.text(
            segment.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::monospace(9.5),
            *color,
        );
        x += width + gap;
        if index + 1 == segments.len() {
            break;
        }
    }
}

fn simulated_version_reply() -> Vec<[u8; USB_FRAME]> {
    let text = b"GF_APP_1.0.3_PACK_01.33.0";
    let mut payload = vec![0u8; 64];
    payload[..text.len()].copy_from_slice(text);
    encode_command(10, 4, &payload, true)
}

fn simulated_sensor_reply() -> Vec<[u8; USB_FRAME]> {
    encode_command(8, 1, &[0x00, 0x00, 0x07, 0x22], true)
}
