//! Bottle Actions, Control Panel and Logs pages.

use super::{hint, section};
use crate::app::{BottleAction, YuteaApp};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use yutea_core::{fsutil, runtime};

fn action_button(ui: &mut egui::Ui, title: &str, desc: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        clicked = ui
            .add(egui::Button::new(RichText::new(title).size(14.5)).min_size(egui::vec2(220.0, 30.0)))
            .clicked();
        hint(ui, desc);
    });
    clicked
}

/// Built-in Windows tools: (title, description, command, arguments).
const CONTROL_PANELS: [(&str, &str, &str, &[&str]); 10] = [
    ("Wine Configuration", "Windows version, audio, graphics and drive options (winecfg)", "winecfg", &[]),
    ("Task Manager", "See and end running Windows programs", "taskmgr", &[]),
    ("Registry Editor", "Edit the bottle's Windows registry", "regedit", &[]),
    ("Control Panel", "Classic Windows Control Panel", "control", &[]),
    ("Game Controllers", "Test gamepads and joysticks", "control", &["joy.cpl"]),
    ("Internet Settings", "Proxy and browser settings", "control", &["inetcpl.cpl"]),
    ("Add/Remove Programs", "Uninstall Windows programs", "uninstaller", &[]),
    ("Command Prompt", "Windows command line (cmd)", "start", &["cmd"]),
    ("File Explorer", "Browse the bottle's drives Windows-style", "explorer", &[]),
    ("Notepad", "Edit text files inside the bottle", "notepad", &[]),
];

impl YuteaApp {
    pub(crate) fn page_actions(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let mut action: Option<BottleAction> = None;
        let mut reset_runtimes = false;

        section(ui, "Programs");
        if action_button(ui, "📂 Open C: Drive", "Show the bottle's Windows drive in Finder") {
            action = Some(BottleAction::OpenC);
        }
        if action_button(ui, "▶ Run Command…", "Run any .exe/.msi and optionally save it as a launcher") {
            action = Some(BottleAction::RunCommand);
        }
        if action_button(ui, "⬇ Install Steam", "Download and install Steam for Windows in this bottle") {
            action = Some(BottleAction::InstallSteam);
        }

        section(ui, "Bottle");
        if action_button(ui, "↻ Simulate Reboot", "Restart Windows inside the bottle (some installers need it)") {
            action = Some(BottleAction::Reboot);
        }
        if action_button(ui, "⏹ Kill All Processes", "Force-quit every program running in this bottle") {
            action = Some(BottleAction::KillAll);
        }
        if action_button(ui, "⟳ Re-apply Settings", "Push Windows version, mouse and display settings into Wine again") {
            action = Some(BottleAction::Reapply);
        }
        if action_button(ui, "✏ Rename…", "Change the bottle's name") {
            action = Some(BottleAction::Rename);
        }
        if action_button(ui, "⧉ Duplicate", "Make an instant copy (uses no extra space until files change)") {
            action = Some(BottleAction::Duplicate);
        }
        if action_button(ui, "⤒ Export to Archive…", "Save the whole bottle as one .yuteabottle file") {
            action = Some(BottleAction::Export);
        }
        if action_button(ui, "🗑 Delete…", "Move the bottle and everything in it to the Trash") {
            action = Some(BottleAction::Delete);
        }

        section(ui, "Troubleshooting");
        if action_button(ui, "Rebuild graphics runtimes", "Recreate the D3DMetal/DXMT copies of Wine on next launch") {
            reset_runtimes = true;
        }

        if let Some(a) = action {
            self.act(&ctx, idx, a);
        }
        if reset_runtimes {
            match runtime::reset_variants() {
                Ok(()) => self.tasks.note(true, "✔ Graphics runtimes will be rebuilt on next launch"),
                Err(e) => self.tasks.note(false, format!("✖ {e:#}")),
            }
        }
    }

    pub(crate) fn page_control_panel(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let mut run: Option<(&str, &str, &[&str])> = None;
        section(ui, "Control Panel");
        hint(ui, "Windows tools that run inside this bottle.");
        ui.add_space(4.0);
        egui::Grid::new("cpl").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
            for (title, desc, cmd, args) in CONTROL_PANELS {
                if ui
                    .add(egui::Button::new(RichText::new(title).size(14.5)).min_size(egui::vec2(200.0, 30.0)))
                    .clicked()
                {
                    run = Some((title, cmd, args));
                }
                hint(ui, desc);
                ui.end_row();
            }
        });
        if let Some((title, cmd, args)) = run {
            let args = args.iter().map(|s| s.to_string()).collect();
            self.run_once(&ctx, idx, title, cmd.to_string(), args);
        }
    }

    pub(crate) fn page_logs(&mut self, ui: &mut egui::Ui, idx: usize) {
        let logs_dir = self.bottles[idx].logs_dir();
        section(ui, "Logs");
        ui.horizontal(|ui| {
            hint(ui, "Output from programs run in this bottle. Set WINEDEBUG in Advanced Settings for more detail.");
            if ui.button("📂 Open logs folder").clicked() {
                let _ = std::fs::create_dir_all(&logs_dir);
                let _ = fsutil::open_path(&logs_dir);
            }
        });
        let mut files: Vec<PathBuf> = std::fs::read_dir(&logs_dir)
            .map(|rd| rd.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();
        files.reverse();
        files.truncate(40);
        if files.is_empty() {
            ui.label(RichText::new("No logs yet.").weak());
            return;
        }
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(260.0);
                egui::ScrollArea::vertical().id_salt("log-list").max_height(420.0).show(ui, |ui| {
                    for f in &files {
                        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                        let selected = self.ui.log_view.as_ref().is_some_and(|(p, _)| p == f);
                        if ui.selectable_label(selected, RichText::new(name).small().monospace()).clicked() {
                            let text = read_tail(f, 128 * 1024);
                            self.ui.log_view = Some((f.clone(), text));
                        }
                    }
                });
            });
            ui.vertical(|ui| {
                if let Some((_, text)) = &self.ui.log_view {
                    egui::ScrollArea::both().id_salt("log-text").max_height(420.0).stick_to_bottom(true).show(ui, |ui| {
                        ui.label(RichText::new(text.as_str()).monospace().small());
                    });
                } else {
                    ui.label(RichText::new("Pick a log on the left.").weak());
                }
            });
        });
    }
}

/// The last `max` bytes of a file as text.
fn read_tail(path: &std::path::Path, max: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = std::fs::File::open(path) else {
        return "(could not open log)".into();
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len > max {
        let _ = f.seek(SeekFrom::Start(len - max));
    }
    let mut buf = Vec::new();
    let _ = f.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf).to_string();
    if text.is_empty() { "(empty)".into() } else { text }
}
