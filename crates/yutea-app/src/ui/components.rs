//! Components & Preferences window: Wine, D3DMetal, DXVK, DXMT, HUD shortcut,
//! game library folder.

use super::{hint, section};
use crate::app::{YuteaApp, ACCENT, BAD, WARN};
use eframe::egui::{self, RichText};
use yutea_core::{
    components::{self, Component},
    runtime,
    settings::HudCorner,
};

const ROSETTA_CMD: &str = "softwareupdate --install-rosetta --agree-to-license";

impl YuteaApp {
    pub(crate) fn window_components(&mut self, ctx: &egui::Context) {
        if !self.ui.components_open {
            return;
        }
        let mut open = true;
        let mut notes: Vec<(bool, String)> = Vec::new();
        let mut settings_changed = false;
        let mut new_hotkey: Option<String> = None;
        let mut auto_setup = false;

        egui::Window::new("Components & Preferences")
            .open(&mut open)
            .default_width(640.0)
            .default_height(560.0)
            .vscroll(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.setting_up {
                        ui.spinner();
                        ui.label("Setting up automatically…");
                    } else if ui
                        .button("⟳ Set up everything automatically")
                        .on_hover_text("Finds or downloads Wine, DXVK and DXMT, and imports D3DMetal from a Game Porting Toolkit .dmg in Downloads")
                        .clicked()
                    {
                        auto_setup = true;
                    }
                });
                hint(ui, "YUTEA does this by itself when it opens. You only need the buttons below to use your own copies.");

                section(ui, "This Mac");
                ui.label(self.sys.summary());
                if !self.sys.rosetta_installed {
                    ui.colored_label(BAD, "Rosetta 2 is not installed. Wine needs it on Apple Silicon. Run in Terminal:");
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(ROSETTA_CMD).monospace());
                        if ui.small_button("Copy").clicked() {
                            ui.ctx().copy_text(ROSETTA_CMD.into());
                        }
                    });
                }
                if self.sys.is_macos && !self.sys.at_least(13, 0) {
                    ui.colored_label(BAD, "YUTEA needs macOS 13 Ventura or newer.");
                } else if self.sys.is_macos && !self.sys.at_least(14, 0) {
                    ui.colored_label(WARN, "On Ventura, use the DXVK or WineD3D backends. D3DMetal and DXMT need macOS 14+.");
                }

                let d3dmetal_wine = self.settings.wine_root.as_deref().is_some_and(|w| runtime::features(w).d3dmetal);
                for kind in Component::ALL {
                    section(ui, kind.label());
                    let ok = components::ok(kind, &self.settings);
                    let path = kind.path(&self.settings).map(|p| p.display().to_string());
                    ui.horizontal(|ui| {
                        if kind == Component::Gptk && !d3dmetal_wine {
                            ui.label("Optional. Can't be used with this Wine.");
                        } else if ok {
                            ui.colored_label(ACCENT, "✔ Ready");
                        } else if path.is_some() {
                            ui.colored_label(BAD, "✖ Folder is not valid");
                        } else {
                            ui.colored_label(WARN, "Not set up");
                        }
                        if let Some(p) = &path {
                            ui.label(RichText::new(p.as_str()).small().monospace());
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Choose folder…").clicked() {
                            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                                match components::normalize(kind, &picked) {
                                    Some(p) => {
                                        yutea_core::fsutil::strip_quarantine(&p);
                                        kind.set_path(&mut self.settings, Some(p));
                                        settings_changed = true;
                                    }
                                    None => notes.push((false, format!("✖ That folder doesn't contain {}", kind.label()))),
                                }
                            }
                        }
                        if kind != Component::Wine && ui.button("Import a copy…").on_hover_text("Copy it into YUTEA so it keeps working after you delete the download").clicked() {
                            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                                match components::import(kind, &picked) {
                                    Ok(p) => {
                                        kind.set_path(&mut self.settings, Some(p));
                                        settings_changed = true;
                                        notes.push((true, format!("✔ Imported {}", kind.label())));
                                    }
                                    Err(e) => notes.push((false, format!("✖ {e:#}"))),
                                }
                            }
                        }
                        if matches!(kind, Component::Wine | Component::Gptk) && ui.button("Auto-detect").clicked() {
                            let found = match kind {
                                Component::Gptk => components::detect_gptk(&self.settings),
                                _ => components::detect_wine(),
                            };
                            match found {
                                // Built into the selected Wine: use it as is.
                                Some(found) if kind == Component::Gptk && components::wine_has_d3dmetal(&found) => {
                                    kind.set_path(&mut self.settings, Some(found));
                                    settings_changed = true;
                                    notes.push((true, "✔ D3DMetal: included in your Game Porting Toolkit Wine".into()));
                                }
                                Some(found) if kind == Component::Gptk => match components::import(kind, &found) {
                                    Ok(p) => {
                                        kind.set_path(&mut self.settings, Some(p));
                                        settings_changed = true;
                                        notes.push((true, "✔ Imported Game Porting Toolkit".into()));
                                    }
                                    Err(e) => notes.push((false, format!("✖ {e:#}"))),
                                },
                                Some(found) => {
                                    // Lets macOS run Wine installed without --no-quarantine.
                                    yutea_core::fsutil::strip_quarantine(&found);
                                    kind.set_path(&mut self.settings, Some(found));
                                    settings_changed = true;
                                }
                                None => notes.push((false, format!("✖ {} not found. {}", kind.label(), kind.how_to_get()))),
                            }
                        }
                        if path.is_some() && ui.button("Clear").clicked() {
                            kind.set_path(&mut self.settings, None);
                            settings_changed = true;
                        }
                    });
                    if kind == Component::Gptk && !d3dmetal_wine {
                        hint(ui, "GTA V Legacy doesn't need it: it uses DXMT below. Only DirectX 12 games (GTA V Enhanced, RDR2) do. Apple made D3DMetal for older Wine versions, and Steam doesn't start in those.");
                    } else if !ok {
                        hint(ui, kind.how_to_get());
                    }
                }

                section(ui, "Performance HUD");
                ui.horizontal(|ui| {
                    ui.label("Shortcut");
                    ui.add(egui::TextEdit::singleline(&mut self.ui.hotkey_text).desired_width(200.0));
                    if ui.button("Apply").clicked() {
                        new_hotkey = Some(self.ui.hotkey_text.trim().to_string());
                    }
                });
                hint(ui, "Format: modifiers + key code, e.g. control+alt+KeyH, shift+super+KeyF, alt+F12  (super = ⌘, alt = Option).");
                ui.label(RichText::new(self.hotkey_status.as_str()).small());
                ui.horizontal(|ui| {
                    ui.label("Position");
                    egui::ComboBox::from_id_salt("hud-corner")
                        .selected_text(self.settings.hud_corner.label())
                        .show_ui(ui, |ui| {
                            for c in HudCorner::ALL {
                                if ui.selectable_value(&mut self.settings.hud_corner, c, c.label()).changed() {
                                    settings_changed = true;
                                }
                            }
                        });
                });

                section(ui, "Game library folder (drive X:)");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(self.settings.library_dir.display().to_string()).monospace());
                    if ui.button("Change…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            self.settings.library_dir = p;
                            settings_changed = true;
                        }
                    }
                });
                hint(ui, "Used for new bottles. Existing bottles: change X: on their Drives page.");
            });

        if auto_setup {
            self.start_auto_setup(ctx);
        }
        if settings_changed {
            self.settings.sync_wine_d3dmetal();
            self.save_settings();
            if let Err(e) = runtime::reset_variants() {
                notes.push((false, format!("✖ {e:#}")));
            }
        }
        if let Some(spec) = new_hotkey {
            let result = match self.hotkey.as_mut() {
                Some(h) => h.change(&spec),
                None => crate::hotkey::HudHotkey::register(ctx, &spec).map(|h| {
                    self.hotkey = Some(h);
                }),
            };
            match result {
                Ok(()) => {
                    self.settings.hud_hotkey = spec.clone();
                    self.save_settings();
                    self.hotkey_status = format!("Shortcut active: {spec}");
                }
                Err(e) => self.hotkey_status = format!("Shortcut not changed: {e:#}"),
            }
        }
        for (ok, msg) in notes {
            self.tasks.note(ok, msg);
        }
        if !open {
            self.ui.components_open = false;
        }
    }
}
