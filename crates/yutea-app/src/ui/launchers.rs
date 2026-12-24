//! Launchers page: one card per saved command with a big Launch button.

use super::hint;
use crate::app::{BottleAction, YuteaApp, ACCENT, ACCENT_DARK, WARN};
use crate::theme::{CARD, LINE, MUTED};
use crate::watch::Status;
use eframe::egui::{self, Color32, RichText};
use yutea_core::launcher::{self, Launcher};
use yutea_core::steam::{self, GameState, SteamState};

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

/// Status line and button text for a card.
struct Look {
    status: String,
    color: Color32,
    button: &'static str,
}

fn look(l: &Launcher, st: Option<&Status>) -> Look {
    let plain = |status: &str, button| Look { status: status.into(), color: MUTED, button };
    if !launcher::is_steam(&l.command) {
        return plain("Windows program", "▶  Launch");
    }
    let Some(st) = st else { return plain("Checking…", "▶  Launch") };
    let Some(app) = steam::app_id(&l.args) else {
        return match st.steam {
            SteamState::Running => Look { status: "● Running".into(), color: ACCENT, button: "▶  Show" },
            SteamState::Leftovers => Look { status: "Crashed. Launch to restart it.".into(), color: WARN, button: "▶  Launch" },
            SteamState::Stopped if !st.steam_installed => plain("Not installed", "▶  Launch"),
            SteamState::Stopped if !st.signed_in => Look { status: "Sign in needed".into(), color: WARN, button: "▶  Sign in" },
            SteamState::Stopped => plain("Not running", "▶  Launch"),
        };
    };
    match st.games.get(&app) {
        Some(GameState::Installed) => Look { status: "Installed".into(), color: ACCENT, button: "▶  Play" },
        Some(GameState::Downloading(p)) => Look {
            status: format!("Downloading in Steam: {:.0}%", p * 100.0),
            color: WARN,
            button: "▶  Continue",
        },
        _ => plain("Not installed yet", "⬇  Install"),
    }
}

/// Coloured square with the launcher's first letter.
fn tile(ui: &mut egui::Ui, name: &str) {
    let hue = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360;
    let fill: Color32 = egui::ecolor::Hsva::new(hue as f32 / 360.0, 0.7, 0.22, 1.0).into();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 10.0, fill);
    let letter = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(22.0), Color32::WHITE);
}

impl YuteaApp {
    pub(crate) fn page_launchers(&mut self, ui: &mut egui::Ui, idx: usize) {
        let ctx = ui.ctx().clone();
        let mut out: Option<CardAction> = None;
        let mut bottle_action: Option<BottleAction> = None;
        let status = self.status(idx);
        let b = &self.bottles[idx];

        if let Some(a) = checklist(ui, &b.config.launchers, status.as_ref()) {
            match a {
                Step::InstallSteam => bottle_action = Some(BottleAction::InstallSteam),
                Step::Launch(l) => out = Some(CardAction::Launch(l)),
            }
        }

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
                    egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0_f32, LINE)).corner_radius(12.0).inner_margin(14.0).show(ui, |ui| {
                        ui.set_width(270.0);
                        let look = look(l, status.as_ref());
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                tile(ui, &l.name);
                                ui.vertical(|ui| {
                                    ui.add_space(2.0);
                                    ui.add(egui::Label::new(RichText::new(&l.name).size(17.0).strong()).truncate())
                                        .on_hover_text(format!("{} {}", l.command, l.args));
                                    ui.label(RichText::new(look.status).small().color(look.color));
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let launch = egui::Button::new(RichText::new(look.button).strong().size(15.0).color(Color32::WHITE))
                                    .fill(ACCENT_DARK)
                                    .min_size(egui::vec2(140.0, 32.0));
                                if ui.add(launch).clicked() {
                                    out = Some(CardAction::Launch(l.clone()));
                                }
                                // Closing Steam's window only hides it (as on Windows),
                                // so Steam keeps running and can show itself again.
                                let is_steam = launcher::is_steam(&l.command) && l.args.trim().is_empty();
                                let running = status.as_ref().is_some_and(|s| s.steam != SteamState::Stopped);
                                if is_steam
                                    && running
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

enum Step {
    InstallSteam,
    Launch(Launcher),
}

/// What is left to do before the bottle's game can be played. Shown until it
/// is installed. Returns the step whose button was clicked.
fn checklist(ui: &mut egui::Ui, launchers: &[Launcher], status: Option<&Status>) -> Option<Step> {
    let st = status?;
    let (game, app) = launchers
        .iter()
        .filter(|l| launcher::is_steam(&l.command))
        .find_map(|l| Some((l, steam::app_id(&l.args)?)))?;
    let state = *st.games.get(&app)?;
    if state == GameState::Installed {
        return None;
    }
    let steam_card = launchers.iter().find(|l| launcher::is_steam(&l.command) && l.args.trim().is_empty());
    let mut clicked = None;
    egui::Frame::new().fill(CARD).stroke(egui::Stroke::new(1.0_f32, LINE)).corner_radius(12.0).inner_margin(14.0).show(ui, |ui| {
        ui.set_width((ui.available_width() - 4.0).min(640.0));
        ui.label(RichText::new(format!("Get {} ready", game.name)).size(16.0).strong());
        let mut row = |ui: &mut egui::Ui, n: u32, done: bool, now: bool, text: &str, button: Option<(&str, Step)>| {
            ui.horizontal(|ui| {
                let (mark, color) = match (done, now) {
                    (true, _) => ("✔".to_string(), ACCENT),
                    (_, true) => (n.to_string(), WARN),
                    _ => (n.to_string(), MUTED),
                };
                ui.add_sized([18.0, 20.0], egui::Label::new(RichText::new(mark).strong().color(color)));
                ui.label(if now { RichText::new(text) } else { RichText::new(text).color(MUTED) });
                if let Some((label, step)) = button.filter(|_| now) {
                    if ui.button(label).clicked() {
                        clicked = Some(step);
                    }
                }
            });
        };
        row(ui, 1, st.steam_installed, !st.steam_installed, "Install Steam in this bottle", Some(("Install Steam", Step::InstallSteam)));
        let sign_in = st.steam_installed && !st.signed_in;
        row(
            ui,
            2,
            st.signed_in,
            sign_in,
            "Sign in to Steam, with \u{201c}Remember me\u{201d} ticked",
            steam_card.map(|l| ("Open Steam", Step::Launch(l.clone()))),
        );
        let install = st.steam_installed && st.signed_in;
        let text = match state {
            GameState::Downloading(p) => format!("{} is downloading: {:.0}%", game.name, p * 100.0),
            _ => format!("Install {} (you need to own it on Steam)", game.name),
        };
        let button = (state == GameState::NotInstalled).then(|| ("Install", Step::Launch(game.clone())));
        row(ui, 3, false, install, &text, button);
    });
    hint(ui, "Steam's window can take up to a minute the first time. After that it opens in a few seconds.");
    ui.add_space(4.0);
    clicked
}
