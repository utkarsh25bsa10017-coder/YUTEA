//! YUTEA: run Windows games and apps on macOS 13 Ventura and newer.

mod app;
mod hotkey;
mod hud;
mod tasks;
mod theme;
mod ui;
mod watch;

use eframe::egui;

fn main() -> eframe::Result {
    let _ = yutea_core::paths::ensure_dirs();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("YUTEA")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([960.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "YUTEA",
        options,
        Box::new(|cc| Ok(Box::new(app::YuteaApp::new(cc)))),
    )
}
