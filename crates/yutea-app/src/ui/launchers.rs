//! Launchers page: one card per saved command with a big Launch button.

use crate::app::{BottleAction, YuteaApp, ACCENT_DARK};
use eframe::egui::{self, RichText};
use yutea_core::launcher::{self, Launcher};

enum CardAction {
    Launch(Launcher),
    Edit(Launcher),
    ExportApp(Launcher),
    QuitSteam,
    Delete(String),
}

fn menu_items(ui: &mut egui::Ui, l: &Launcher, out: &mut Option<CardAction>) {
    if ui.button("▶ Launch").clicked() {
        *out = Some(CardAction::Launch(l.clone()));
        ui.close_menu();
    }
    if launcher::is_steam(&l.command) && ui.button("■ Quit Steam").clicked() {
        *out = Some(CardAction::QuitSteam);
        ui.close_menu();
    }
    if ui.button("✏ Edit…").clicked() {
        *out = Some(CardAction::Edit(l.clone()));
        ui.close_menu();
    }
    if ui.button("Create Mac app in ~/Applications").clicked() {
        *out = Some(CardAction::ExportApp(l.clone()));
        ui.close_menu();
    }
    ui.separator();
    if ui.button("🗑 Delete launcher").clicked() {
        *out = Some(CardAction::Delete(l.id.clone()));
        ui.close_menu();
    }
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let tail: String = s.chars().rev().take(max - 1).collect::<Vec<_>>().into_iter().rev().collect();
    format!("…{tail}")
}

impl YuteaApp {
    pub(crate) fn page_launchers(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let mut out: Option<CardAction> = None;
        let mut bottle_action: Option<BottleAction> = None;
        let b = &self.bottles[idx];

        if b.config.launchers.is_empty() {
            ui.add_space(20.0);
            ui.label(RichText::new("No launchers yet").size(18.0));
            ui.label("Install Steam, or run a program and save it as a launcher.");
            ui.horizontal(|ui| {
                if ui.button("⬇ Install Steam").clicked() {
                    bottle_action = Some(BottleAction::InstallSteam);
                }
                if ui.button("▶ Run Command…").clicked() {
                    bottle_action = Some(BottleAction::RunCommand);
                }
            });
        }

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);
            for l in &b.config.launchers {
                // Sense clicks on the card *before* its contents are added, so
                // the Launch and ⋯ buttons stay on top. (Calling interact() on
                // the finished frame put an invisible layer over them that ate
                // every left click.)
                let card = ui.scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.set_width(240.0);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&l.name).size(16.0).strong());
                        ui.label(RichText::new(shorten(&l.command, 34)).small().weak())
                            .on_hover_text(l.command.as_str());
                        let args = if l.args.is_empty() { " ".to_string() } else { shorten(&l.args, 34) };
                        ui.label(RichText::new(args).small().monospace());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let launch = egui::Button::new(RichText::new("▶  Launch").strong().size(15.0))
                                .fill(ACCENT_DARK)
                                .min_size(egui::vec2(150.0, 32.0));
                            if ui.add(launch).clicked() {
                                out = Some(CardAction::Launch(l.clone()));
                            }
                            // Closing Steam's window only hides it (as on Windows),
                            // so Steam keeps running and can show itself again.
                            if launcher::is_steam(&l.command)
                                && ui
                                    .button("■ Quit")
                                    .on_hover_text("Quit Steam properly. Closing its window only hides it, and Steam keeps running.")
                                    .clicked()
                            {
                                out = Some(CardAction::QuitSteam);
                            }
                            ui.menu_button("⋯", |ui| menu_items(ui, l, &mut out));
                        });
                    });
                    });
                });
                card.response.context_menu(|ui| menu_items(ui, l, &mut out));
            }
        });

        if !b.config.launchers.is_empty() {
            ui.add_space(10.0);
            if ui.button("➕ Add launcher (Run Command)…").clicked() {
                bottle_action = Some(BottleAction::RunCommand);
            }
        }

        if let Some(a) = bottle_action {
            self.act(&ctx, idx, a);
        }
        match out {
            Some(CardAction::Launch(l)) => self.launch(&ctx, idx, l),
            Some(CardAction::Edit(l)) => self.ui.edit_launcher = Some(l),
            Some(CardAction::ExportApp(l)) => {
                match launcher::export_macos_app(&self.bottles[idx], &l, &Self::cli_path()) {
                    Ok(app) => self.tasks.note(true, format!("✔ Created {}", app.display())),
                    Err(e) => self.tasks.note(false, format!("✖ {e:#}")),
                }
            }
            Some(CardAction::QuitSteam) => self.act(&ctx, idx, BottleAction::QuitSteam),
            Some(CardAction::Delete(id)) => {
                self.bottles[idx].config.launchers.retain(|l| l.id != id);
                self.save_bottle(idx);
            }
            None => {}
        }
    }
}
