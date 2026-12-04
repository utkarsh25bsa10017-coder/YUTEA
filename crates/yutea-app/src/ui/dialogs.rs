//! Windows that pop up over the main view: New Bottle, Run Command, Rename,
//! Delete, Edit Launcher.

use super::hint;
use crate::app::{YuteaApp, ACCENT_DARK, BAD};
use crate::tasks::Done;
use eframe::egui::{self, Align2, RichText};
use yutea_core::{
    bottle::Bottle, drives, fsutil, launcher, launcher::Launcher, profiles, wine, WindowsVersion,
};

pub struct NewBottleForm {
    pub name: String,
    pub windows: WindowsVersion,
    pub profile: Option<&'static str>,
}

impl Default for NewBottleForm {
    fn default() -> Self {
        Self { name: String::new(), windows: WindowsVersion::Win10, profile: Some("steam") }
    }
}

#[derive(Default)]
pub struct RunCommandForm {
    pub command: String,
    pub args: String,
    pub save_name: String,
    pub make_mac_app: bool,
}

fn modal<'open>(title: &str) -> egui::Window<'open> {
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
}

impl YuteaApp {
    pub(crate) fn dialogs(&mut self, ctx: &egui::Context) {
        self.dialog_new_bottle(ctx);
        self.dialog_run_command(ctx);
        self.dialog_rename(ctx);
        self.dialog_delete(ctx);
        self.dialog_edit_launcher(ctx);
        self.window_components(ctx);
    }

    fn dialog_new_bottle(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.ui.new_bottle.take() else { return };
        let mut open = true;
        let mut create = false;
        modal("New Bottle").open(&mut open).show(ctx, |ui| {
            egui::Grid::new("new-bottle").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(&mut form.name).hint_text("e.g. Games").desired_width(260.0));
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    create = true;
                }
                ui.end_row();
                ui.label("Template");
                egui::ComboBox::from_id_salt("nb-win")
                    .width(260.0)
                    .selected_text(form.windows.label())
                    .show_ui(ui, |ui| {
                        for v in WindowsVersion::ALL {
                            ui.selectable_value(&mut form.windows, v, v.label());
                        }
                    });
                ui.end_row();
                ui.label("Tuned for");
                let current = form.profile.and_then(profiles::find).map_or("Nothing specific", |p| p.name);
                egui::ComboBox::from_id_salt("nb-profile")
                    .width(260.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut form.profile, None, "Nothing specific");
                        for p in profiles::all() {
                            ui.selectable_value(&mut form.profile, Some(p.id), p.name).on_hover_text(p.summary);
                        }
                    });
                ui.end_row();
            });
            if let Some(p) = form.profile.and_then(profiles::find) {
                hint(ui, p.summary);
            }
            ui.add_space(6.0);
            if ui
                .add_enabled(
                    !form.name.trim().is_empty(),
                    egui::Button::new(RichText::new("Create").strong()).fill(ACCENT_DARK).min_size(egui::vec2(120.0, 28.0)),
                )
                .clicked()
            {
                create = true;
            }
        });
        if create && !form.name.trim().is_empty() {
            let profile = form.profile.and_then(profiles::find);
            if let Some(p) = profile {
                if form.windows == WindowsVersion::Win10 {
                    form.windows = p.windows;
                }
            }
            match Bottle::create(&form.name, form.windows, profile, &self.settings.library_dir) {
                Ok(b) => {
                    self.selected = Some(b.dir.clone());
                    self.bottles.push(b.clone());
                    let (s, sys) = (self.settings.clone(), self.sys.clone());
                    let dir = b.dir.clone();
                    self.tasks.spawn(ctx, format!("Setting up Windows in {}", b.config.name), move || {
                        wine::init_bottle(&s, &sys, &b)?;
                        Ok(Done::select(dir, "ready"))
                    });
                }
                Err(e) => self.tasks.note(false, format!("✖ {e:#}")),
            }
            return;
        }
        if open {
            self.ui.new_bottle = Some(form);
        }
    }

    fn dialog_run_command(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.sel() else {
            self.ui.run_command = None;
            return;
        };
        let Some(mut form) = self.ui.run_command.take() else { return };
        let bottle = self.bottles[idx].clone();
        let mut open = true;
        let mut run = false;
        let mut save = false;
        modal("Run Command").open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new(format!("in bottle \"{}\"", bottle.config.name)).weak());
            egui::Grid::new("run-cmd").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Command");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut form.command)
                            .hint_text(r"C:\Program Files\Game\game.exe")
                            .desired_width(340.0),
                    );
                    if ui.button("Browse…").clicked() {
                        let start = if bottle.drive_c().is_dir() { bottle.drive_c() } else { bottle.dir.clone() };
                        if let Some(p) = rfd::FileDialog::new()
                            .set_directory(start)
                            .add_filter("Windows programs", &["exe", "msi", "bat", "lnk"])
                            .pick_file()
                        {
                            form.command = drives::to_windows(&bottle, &p)
                                .unwrap_or_else(|| p.to_string_lossy().to_string());
                            if form.save_name.is_empty() {
                                form.save_name = p
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().to_string())
                                    .unwrap_or_default();
                            }
                        }
                    }
                });
                ui.end_row();
                ui.label("Arguments");
                ui.add(egui::TextEdit::singleline(&mut form.args).hint_text("optional").desired_width(340.0));
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !form.command.trim().is_empty(),
                        egui::Button::new(RichText::new("▶ Run").strong()).fill(ACCENT_DARK).min_size(egui::vec2(100.0, 28.0)),
                    )
                    .clicked()
                {
                    run = true;
                }
            });
            ui.separator();
            ui.label(RichText::new("Save Command as a Launcher").strong());
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut form.save_name).hint_text("Launcher name").desired_width(220.0));
                ui.checkbox(&mut form.make_mac_app, "Also create a Mac app");
                if ui
                    .add_enabled(
                        !form.command.trim().is_empty() && !form.save_name.trim().is_empty(),
                        egui::Button::new("💾 Save"),
                    )
                    .clicked()
                {
                    save = true;
                }
            });
            hint(ui, "Mac apps go to ~/Applications/YUTEA Launchers and can be put in the Dock.");
        });

        if run {
            let args = fsutil::split_args(&form.args);
            let name = if form.save_name.trim().is_empty() { "Command".to_string() } else { form.save_name.trim().to_string() };
            self.run_once(ctx, idx, &name, form.command.trim().to_string(), args);
        }
        if save {
            let l = Launcher::new(form.save_name.trim(), form.command.trim(), form.args.trim());
            self.bottles[idx].config.launchers.push(l.clone());
            self.save_bottle(idx);
            self.tasks.note(true, format!("✔ Saved launcher \"{}\"", l.name));
            if form.make_mac_app {
                match launcher::export_macos_app(&self.bottles[idx], &l, &Self::cli_path()) {
                    Ok(app) => self.tasks.note(true, format!("✔ Created {}", app.display())),
                    Err(e) => self.tasks.note(false, format!("✖ {e:#}")),
                }
            }
            self.tab = crate::app::Tab::Launchers;
            return;
        }
        if open {
            self.ui.run_command = Some(form);
        }
    }

    fn dialog_rename(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.sel() else { return };
        let Some(mut name) = self.ui.rename.take() else { return };
        let mut open = true;
        let mut ok = false;
        modal("Rename Bottle").open(&mut open).show(ctx, |ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(260.0));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ok = true;
            }
            if ui.button("Rename").clicked() {
                ok = true;
            }
        });
        if ok && !name.trim().is_empty() {
            let (s, sys, mut b) = (self.settings.clone(), self.sys.clone(), self.bottles[idx].clone());
            self.tasks.spawn(ctx, format!("Renaming {}", b.config.name), move || {
                if let Ok(c) = wine::context(&s, &sys, &b) {
                    let _ = c.kill_all();
                }
                b.rename(&name)?;
                Ok(Done::select(b.dir.clone(), format!("now \"{}\"", b.config.name)))
            });
            return;
        }
        if open {
            self.ui.rename = Some(name);
        }
    }

    fn dialog_delete(&mut self, ctx: &egui::Context) {
        if !self.ui.confirm_delete {
            return;
        }
        let Some(idx) = self.sel() else {
            self.ui.confirm_delete = false;
            return;
        };
        let mut open = true;
        let mut delete = false;
        let name = self.bottles[idx].config.name.clone();
        modal("Delete Bottle").open(&mut open).show(ctx, |ui| {
            ui.label(format!("Move \"{name}\" and everything installed in it to the Trash?"));
            hint(ui, "Games downloaded to the YUTEA folder (drive X:) are kept.");
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(RichText::new("Delete").strong()).fill(BAD)).clicked() {
                    delete = true;
                }
                if ui.button("Cancel").clicked() {
                    self.ui.confirm_delete = false;
                }
            });
        });
        if !open {
            self.ui.confirm_delete = false;
        }
        if delete {
            self.ui.confirm_delete = false;
            let (s, sys, b) = (self.settings.clone(), self.sys.clone(), self.bottles[idx].clone());
            self.selected = None;
            self.tasks.spawn(ctx, format!("Deleting {name}"), move || {
                if let Ok(c) = wine::context(&s, &sys, &b) {
                    let _ = c.kill_all();
                }
                b.delete()?;
                Ok(Done::msg("moved to Trash"))
            });
        }
    }

    fn dialog_edit_launcher(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.sel() else { return };
        let Some(mut l) = self.ui.edit_launcher.take() else { return };
        let mut open = true;
        let mut save = false;
        modal("Edit Launcher").open(&mut open).show(ctx, |ui| {
            egui::Grid::new("edit-launcher").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(340.0));
                ui.end_row();
                ui.label("Command");
                ui.add(egui::TextEdit::singleline(&mut l.command).desired_width(340.0));
                ui.end_row();
                ui.label("Arguments");
                ui.add(egui::TextEdit::singleline(&mut l.args).desired_width(340.0));
                ui.end_row();
                ui.label("Start in");
                ui.add(egui::TextEdit::singleline(&mut l.workdir).hint_text("program's folder").desired_width(340.0));
                ui.end_row();
            });
            if ui.add(egui::Button::new("💾 Save").fill(ACCENT_DARK)).clicked() {
                save = true;
            }
        });
        if save {
            if let Some(slot) = self.bottles[idx].config.launchers.iter_mut().find(|x| x.id == l.id) {
                *slot = l;
            }
            self.save_bottle(idx);
            return;
        }
        if open {
            self.ui.edit_launcher = Some(l);
        }
    }
}
