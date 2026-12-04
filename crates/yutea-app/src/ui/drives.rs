//! Drives page: map Mac folders to Windows drive letters, and set up the
//! YUTEA folder as a Steam library on the Mac's own disk.

use super::{hint, section};
use crate::app::{YuteaApp, WARN};
use crate::tasks::Done;
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use yutea_core::{
    drives::{self, DriveMapping, LIBRARY_LETTER},
    fsutil, steam,
};

const PRIVACY_URL: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

/// Try writing into a folder so macOS asks for permission if it needs to.
fn check_access(path: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
    let probe = path.join(".yutea-access-check");
    std::fs::write(&probe, b"ok").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

impl YuteaApp {
    pub(crate) fn page_drives(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let library_dir = self.settings.library_dir.clone();
        let b = &mut self.bottles[idx];
        let before = b.config.clone();
        let mut notes: Vec<(bool, String)> = Vec::new();
        let mut register_steam = false;

        section(ui, "Drives");
        hint(ui, "Each drive letter points to a folder on your Mac. Programs in the bottle see them as normal Windows drives.");
        let mut remove: Option<usize> = None;
        egui::Grid::new("drives").num_columns(5).spacing([10.0, 8.0]).striped(true).show(ui, |ui| {
            ui.label(RichText::new("Drive").strong());
            ui.label(RichText::new("Mac folder").strong());
            ui.label(RichText::new("Label").strong());
            ui.label("");
            ui.label("");
            ui.end_row();

            ui.label(RichText::new("C:").monospace().strong());
            ui.label(RichText::new(b.drive_c().display().to_string()).small());
            ui.label("Windows (bottle)");
            if ui.button("📂 Browse").on_hover_text("Open C: in Finder").clicked() {
                let _ = fsutil::open_path(&b.drive_c());
            }
            ui.label("");
            ui.end_row();

            for (i, d) in b.config.drives.iter_mut().enumerate() {
                ui.label(RichText::new(format!("{}:", d.letter.to_ascii_uppercase())).monospace().strong());
                ui.horizontal(|ui| {
                    let mut text = d.path.to_string_lossy().to_string();
                    if ui.add(egui::TextEdit::singleline(&mut text).desired_width(300.0)).changed() {
                        d.path = PathBuf::from(text);
                    }
                    if ui.button("Browse…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_directory(&d.path).pick_folder() {
                            d.path = p;
                        }
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(140.0));
                if ui.button("📂 Open").clicked() {
                    let _ = fsutil::open_path(&d.path);
                }
                if ui.small_button("✖").on_hover_text("Remove this drive").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            b.config.drives.remove(i);
        }

        let free = drives::free_letters(b);
        if let Some(&first) = free.first() {
            ui.horizontal(|ui| {
                let id = egui::Id::new(("new-drive-letter", b.dir.clone()));
                let mut letter: char = ui.data(|d| d.get_temp(id)).unwrap_or(first);
                if !free.contains(&letter) {
                    letter = first;
                }
                egui::ComboBox::from_id_salt("new-letter")
                    .width(60.0)
                    .selected_text(format!("{}:", letter.to_ascii_uppercase()))
                    .show_ui(ui, |ui| {
                        for l in &free {
                            ui.selectable_value(&mut letter, *l, format!("{}:", l.to_ascii_uppercase()));
                        }
                    });
                ui.data_mut(|d| d.insert_temp(id, letter));
                if ui.button("＋ Add drive from Mac folder…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        let label = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        b.config.drives.push(DriveMapping { letter, path: p, label });
                    }
                }
            });
        }

        // ---- Steam library on the Mac --------------------------------------
        section(ui, "Download games to your Mac's YUTEA folder");
        ui.label(format!(
            "Drive X: is your Mac folder {}. In Steam: Settings → Storage → Add Drive. Steam then offers both drives:",
            library_dir.display()
        ));
        ui.label(RichText::new("   • C:  inside the bottle\n   • X:  the YUTEA folder on your Mac (easy to find, back up, and shared between bottles)").small());
        ui.horizontal_wrapped(|ui| {
            let has_x = b.config.drives.iter().any(|d| d.letter.eq_ignore_ascii_case(&LIBRARY_LETTER));
            if !has_x && ui.button("Map X: to the YUTEA folder").clicked() {
                b.config.drives.retain(|d| !d.letter.eq_ignore_ascii_case(&LIBRARY_LETTER));
                b.config.drives.push(DriveMapping {
                    letter: LIBRARY_LETTER,
                    path: library_dir.clone(),
                    label: "YUTEA (Mac)".into(),
                });
            }
            if ui
                .button("Add X: to Steam's library list")
                .on_hover_text("Creates X:\\SteamLibrary and registers it with Steam. Quit Steam first.")
                .clicked()
            {
                register_steam = true;
            }
            if ui.button("📂 Open YUTEA folder").clicked() {
                let _ = std::fs::create_dir_all(&library_dir);
                let _ = fsutil::open_path(&library_dir);
            }
        });
        if !steam::is_installed(b) {
            ui.colored_label(WARN, "Steam isn't installed in this bottle yet (Install Software → Steam).");
        }

        // ---- macOS permissions --------------------------------------------
        section(ui, "macOS access");
        hint(ui, "Folders in Documents, Desktop, Downloads or on external drives need permission. Checking a folder makes macOS ask if needed.");
        ui.horizontal(|ui| {
            if ui.button("Check access to all drives").clicked() {
                for d in &b.config.drives {
                    if d.path == std::path::Path::new("/") {
                        continue;
                    }
                    match check_access(&d.path) {
                        Ok(()) => notes.push((true, format!("✔ {}: can read and write {}", d.letter.to_ascii_uppercase(), d.path.display()))),
                        Err(e) => notes.push((false, format!("✖ {}: {} — {e}", d.letter.to_ascii_uppercase(), d.path.display()))),
                    }
                }
            }
            if ui.button("Open Full Disk Access settings").clicked() {
                let _ = std::process::Command::new("open").arg(PRIVACY_URL).spawn();
            }
        });

        let changed = b.config != before;
        let snapshot = b.clone();
        if changed {
            self.save_bottle(idx);
            if let Err(e) = drives::apply(&snapshot) {
                notes.push((false, format!("✖ Could not update drives: {e:#}")));
            }
        }
        for (ok, msg) in notes {
            self.tasks.note(ok, msg);
        }
        if register_steam {
            self.tasks.spawn(&ctx, "Adding X: to Steam", move || {
                let dir = steam::register_library(&snapshot, LIBRARY_LETTER)?;
                Ok(Done::msg(format!("library at {} — restart Steam", dir.display())))
            });
        }
    }
}
