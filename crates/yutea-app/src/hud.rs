//! Performance HUD: a small always-on-top, click-through overlay with system
//! status (CPU, GPU, memory, running Windows programs). The in-game FPS counter
//! comes from Apple's Metal Performance HUD, which YUTEA turns on for games
//! launched while the HUD is enabled.

use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sysinfo::{ProcessesToUpdate, System};
use yutea_core::settings::{HudCorner, Settings};

#[derive(Clone, Default)]
pub struct Stats {
    pub cpu: f32,
    pub cores: usize,
    pub mem_used: u64,
    pub mem_total: u64,
    pub swap_used: u64,
    pub gpu: Option<f32>,
    pub gpu_mem: Option<u64>,
    pub wine_procs: usize,
    pub programs: Vec<String>,
}

pub struct Hud {
    visible: Arc<AtomicBool>,
    stats: Arc<Mutex<Stats>>,
    started: bool,
}

const SIZE: [f32; 2] = [280.0, 205.0];

/// Wine's own helper processes, hidden from the "running" list.
const WINE_HELPERS: [&str; 12] = [
    "services.exe", "winedevice.exe", "explorer.exe", "plugplay.exe", "svchost.exe", "rpcss.exe",
    "conhost.exe", "start.exe", "steamwebhelper.exe", "tabtip.exe", "rundll32.exe", "wineboot.exe",
];

impl Hud {
    pub fn new() -> Self {
        Self {
            visible: Arc::new(AtomicBool::new(false)),
            stats: Arc::new(Mutex::new(Stats::default())),
            started: false,
        }
    }

    pub fn set_visible(&mut self, on: bool) {
        self.visible.store(on, Ordering::Relaxed);
        if on && !self.started {
            self.started = true;
            let visible = self.visible.clone();
            let stats = self.stats.clone();
            std::thread::spawn(move || {
                let mut sys = System::new();
                loop {
                    if visible.load(Ordering::Relaxed) {
                        let s = sample(&mut sys);
                        if let Ok(mut lock) = stats.lock() {
                            *lock = s;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1000));
                }
            });
        }
    }

    pub fn show(&self, ctx: &egui::Context, settings: &Settings) {
        if !self.visible.load(Ordering::Relaxed) {
            return;
        }
        let stats = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
        let monitor = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(egui::vec2(1440.0, 900.0));
        let margin = 16.0;
        let (x, y) = match settings.hud_corner {
            HudCorner::TopRight => (monitor.x - SIZE[0] - margin, 40.0),
            HudCorner::TopLeft => (margin, 40.0),
            HudCorner::BottomRight => (monitor.x - SIZE[0] - margin, monitor.y - SIZE[1] - margin),
            HudCorner::BottomLeft => (margin, monitor.y - SIZE[1] - margin),
        };
        let builder = egui::ViewportBuilder::default()
            .with_title("YUTEA HUD")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_resizable(false)
            .with_inner_size(SIZE)
            .with_position([x, y]);
        let hotkey = settings.hud_hotkey.clone();
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("yutea-hud"),
            builder,
            move |ctx, _class| {
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::default()
                            .fill(Color32::from_black_alpha(200))
                            .inner_margin(10.0),
                    )
                    .show(ctx, |ui| draw(ui, &stats, &hotkey));
            },
        );
        ctx.request_repaint_after(Duration::from_millis(1000));
    }
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / 1_073_741_824.0
}

fn meter(ui: &mut egui::Ui, name: &str, frac: f32, text: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{name:<4}")).monospace().color(Color32::LIGHT_GRAY));
        let color = if frac > 0.9 {
            Color32::from_rgb(235, 87, 87)
        } else if frac > 0.7 {
            Color32::from_rgb(242, 201, 76)
        } else {
            Color32::from_rgb(118, 185, 0)
        };
        ui.add(
            egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                .desired_width(150.0)
                .fill(color)
                .text(RichText::new(text).monospace().color(Color32::WHITE)),
        );
    });
}

fn draw(ui: &mut egui::Ui, s: &Stats, hotkey: &str) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(
        RichText::new("YUTEA PERFORMANCE")
            .strong()
            .color(Color32::from_rgb(118, 185, 0)),
    );
    ui.label(
        RichText::new("FPS: Metal HUD in game window")
            .small()
            .color(Color32::LIGHT_GRAY),
    );
    meter(ui, "CPU", s.cpu / 100.0, format!("{:.0}% · {} cores", s.cpu, s.cores));
    match s.gpu {
        Some(g) => {
            let mem = s.gpu_mem.map(|m| format!(" · {:.1} GB", gb(m))).unwrap_or_default();
            meter(ui, "GPU", g / 100.0, format!("{g:.0}%{mem}"));
        }
        None => meter(ui, "GPU", 0.0, "n/a".into()),
    }
    let mem_frac = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
    meter(ui, "RAM", mem_frac, format!("{:.1} / {:.1} GB", gb(s.mem_used), gb(s.mem_total)));
    ui.label(
        RichText::new(format!("Swap {:.1} GB · Wine processes {}", gb(s.swap_used), s.wine_procs))
            .small()
            .monospace()
            .color(Color32::LIGHT_GRAY),
    );
    if !s.programs.is_empty() {
        ui.label(
            RichText::new(format!("Running: {}", s.programs.join(", ")))
                .small()
                .color(Color32::WHITE),
        );
    }
    ui.label(RichText::new(format!("{hotkey} to hide")).small().color(Color32::GRAY));
}

fn sample(sys: &mut System) -> Stats {
    sys.refresh_cpu_usage();
    sys.refresh_memory();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut wine_procs = 0;
    let mut programs: Vec<String> = Vec::new();
    for p in sys.processes().values() {
        let name = p.name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        if lower.contains("wine") || lower.ends_with(".exe") {
            wine_procs += 1;
        }
        if lower.ends_with(".exe") && !WINE_HELPERS.contains(&lower.as_str()) && !programs.contains(&name) {
            programs.push(name);
        }
    }
    programs.truncate(3);
    let (gpu, gpu_mem) = gpu_stats();
    Stats {
        cpu: sys.global_cpu_usage(),
        cores: sys.cpus().len(),
        mem_used: sys.used_memory(),
        mem_total: sys.total_memory(),
        swap_used: sys.used_swap(),
        gpu,
        gpu_mem,
        wine_procs,
        programs,
    }
}

/// GPU busy % and memory in use, read from the GPU driver's statistics.
#[cfg(target_os = "macos")]
fn gpu_stats() -> (Option<f32>, Option<u64>) {
    let Ok(out) = std::process::Command::new("ioreg")
        .args(["-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"])
        .output()
    else {
        return (None, None);
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let number = |key: &str| -> Option<u64> {
        let pat = format!("\"{key}\"=");
        let start = text.find(&pat)? + pat.len();
        text[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect::<String>()
            .parse()
            .ok()
    };
    (
        number("Device Utilization %").map(|v| v as f32),
        number("In use system memory"),
    )
}

#[cfg(not(target_os = "macos"))]
fn gpu_stats() -> (Option<f32>, Option<u64>) {
    (None, None)
}
