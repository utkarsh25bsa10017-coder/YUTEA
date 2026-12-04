//! Advanced Settings: environment variables, DLL overrides, debug output and
//! the raw bottle config file editor.

use super::{hint, section};
use crate::app::{YuteaApp, BAD};
use eframe::egui::{self, RichText};
use yutea_core::{bottle::BottleConfig, wine};

const DLL_MODES: [(&str, &str); 5] = [
    ("n,b", "Native, then builtin"),
    ("b,n", "Builtin, then native"),
    ("n", "Native only"),
    ("b", "Builtin only"),
    ("", "Disabled"),
];

impl YuteaApp {
    pub(crate) fn page_advanced(&mut self, ui: &mut egui::Ui, idx: usize) {
        let settings = &self.settings;
        let sys = &self.sys;
        let form = &mut self.ui;
        let b = &mut self.bottles[idx];
        let before = b.config.clone();

        // ---- Environment variables ----------------------------------------
        section(ui, "Environment variables");
        hint(ui, "Passed to every program in this bottle. Example: DXVK_ASYNC = 1");
        let mut remove_env: Option<String> = None;
        egui::Grid::new("env-grid").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
            for (k, v) in b.config.env.iter_mut() {
                ui.label(RichText::new(k.as_str()).monospace());
                ui.add(egui::TextEdit::singleline(v).desired_width(320.0).font(egui::TextStyle::Monospace));
                if ui.small_button("✖").clicked() {
                    remove_env = Some(k.clone());
                }
                ui.end_row();
            }
            ui.add(egui::TextEdit::singleline(&mut form.new_env.0).hint_text("NAME").desired_width(180.0));
            ui.add(egui::TextEdit::singleline(&mut form.new_env.1).hint_text("value").desired_width(320.0));
            if ui.button("Add").clicked() && !form.new_env.0.trim().is_empty() {
                let (k, v) = std::mem::take(&mut form.new_env);
                b.config.env.insert(k.trim().to_string(), v);
            }
            ui.end_row();
        });
        if let Some(k) = remove_env {
            b.config.env.remove(&k);
        }

        // ---- DLL overrides -------------------------------------------------
        section(ui, "DLL overrides");
        hint(ui, "Use a game's own copy of a Windows DLL (native) or Wine's (builtin). The graphics backend manages d3d9/d3d10core/d3d11/dxgi.");
        let mut remove_dll: Option<String> = None;
        egui::Grid::new("dll-grid").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
            for (name, mode) in b.config.dll_overrides.iter_mut() {
                ui.label(RichText::new(name.as_str()).monospace());
                let label = DLL_MODES.iter().find(|(m, _)| m == mode).map_or(mode.as_str(), |(_, l)| l);
                egui::ComboBox::from_id_salt(("dll", name.as_str()))
                    .width(200.0)
                    .selected_text(label)
                    .show_ui(ui, |ui| {
                        for (m, l) in DLL_MODES {
                            ui.selectable_value(mode, m.to_string(), l);
                        }
                    });
                if ui.small_button("✖").clicked() {
                    remove_dll = Some(name.clone());
                }
                ui.end_row();
            }
            ui.add(egui::TextEdit::singleline(&mut form.new_dll.0).hint_text("dll name, e.g. dinput8").desired_width(180.0));
            if form.new_dll.1.is_empty() {
                form.new_dll.1 = "n,b".into();
            }
            egui::ComboBox::from_id_salt("new-dll-mode")
                .width(200.0)
                .selected_text(form.new_dll.1.as_str())
                .show_ui(ui, |ui| {
                    for (m, l) in DLL_MODES {
                        ui.selectable_value(&mut form.new_dll.1, m.to_string(), l);
                    }
                });
            if ui.button("Add").clicked() && !form.new_dll.0.trim().is_empty() {
                let name = form.new_dll.0.trim().trim_end_matches(".dll").to_lowercase();
                b.config.dll_overrides.insert(name, form.new_dll.1.clone());
                form.new_dll.0.clear();
            }
            ui.end_row();
        });
        if let Some(n) = remove_dll {
            b.config.dll_overrides.remove(&n);
        }

        // ---- Debugging -----------------------------------------------------
        section(ui, "Debugging");
        egui::Grid::new("dbg-grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("WINEDEBUG");
            ui.add(egui::TextEdit::singleline(&mut b.config.debug_channels).desired_width(260.0).hint_text("-all"))
                .on_hover_text("-all = quiet (fastest). Example for troubleshooting: +seh,+loaddll");
            ui.end_row();
            ui.label("DXVK HUD");
            ui.add(egui::TextEdit::singleline(&mut b.config.graphics.dxvk_hud).desired_width(260.0).hint_text("fps,frametimes,gpuload"))
                .on_hover_text("Only used with the DXVK backend.");
            ui.end_row();
        });

        egui::CollapsingHeader::new("Environment Wine will start with")
            .default_open(false)
            .show(ui, |ui| {
                let backend = wine::effective_backend(settings, sys, b);
                let env = wine::environment(settings, sys, b, backend);
                egui::Grid::new("env-preview").num_columns(2).striped(true).show(ui, |ui| {
                    for (k, v) in env {
                        ui.label(RichText::new(k).monospace());
                        ui.label(RichText::new(v).monospace().small());
                        ui.end_row();
                    }
                });
            });

        // ---- Raw config file -----------------------------------------------
        egui::CollapsingHeader::new(format!("Edit config file ({})", yutea_core::bottle::CONFIG_FILE))
            .default_open(false)
            .show(ui, |ui| {
                hint(ui, &b.config_path().display().to_string());
                let stale = form.toml_buffer.as_ref().is_none_or(|(dir, _)| dir != &b.dir);
                if stale {
                    form.toml_buffer = Some((b.dir.clone(), b.config.to_toml().unwrap_or_default()));
                    form.toml_error = None;
                }
                if let Some((_, text)) = form.toml_buffer.as_mut() {
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .code_editor()
                            .desired_rows(22)
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("💾 Save config").clicked() {
                            match BottleConfig::from_toml(text) {
                                Ok(cfg) => {
                                    b.config = cfg;
                                    form.toml_error = None;
                                }
                                Err(e) => form.toml_error = Some(format!("{e:#}")),
                            }
                        }
                        if ui.button("↺ Reload").clicked() {
                            *text = b.config.to_toml().unwrap_or_default();
                            form.toml_error = None;
                        }
                    });
                }
                if let Some(err) = &form.toml_error {
                    ui.colored_label(BAD, err.as_str());
                }
            });

        let changed = b.config != before;
        if changed {
            // Keep the raw editor in sync with edits made through the form.
            if let Ok(text) = b.config.to_toml() {
                form.toml_buffer = Some((b.dir.clone(), text));
            }
            self.save_bottle(idx);
        }
    }
}
