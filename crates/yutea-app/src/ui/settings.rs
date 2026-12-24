//! Settings page: game profile, Windows version, graphics, sync, HUD, mouse.

use super::{hint, section};
use crate::app::{BottleAction, YuteaApp, WARN};
use eframe::egui::{self, RichText};
use yutea_core::{
    bottle::{MouseSettings, WarpOverride},
    profiles, wine, Backend, WindowsVersion,
};

impl YuteaApp {
    pub(crate) fn page_settings(&mut self, ui: &mut egui::Ui, idx: usize) {
        let settings = &self.settings;
        let sys = &self.sys;
        let b = &mut self.bottles[idx];
        let before = b.config.clone();
        let mut reapply = false;

        // ---- Game profile -------------------------------------------------
        section(ui, "Game profile");
        let mut pick = b.config.profile.clone();
        let current_name = pick
            .as_deref()
            .and_then(profiles::find)
            .map_or("None", |p| p.name);
        egui::ComboBox::from_id_salt("profile")
            .width(320.0)
            .selected_text(current_name)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, "None");
                for p in profiles::all() {
                    ui.selectable_value(&mut pick, Some(p.id.to_string()), p.name)
                        .on_hover_text(p.summary);
                }
            });
        if pick != b.config.profile {
            match pick.as_deref().and_then(profiles::find) {
                Some(p) => b.apply_profile(p),
                None => b.config.profile = None,
            }
        }
        if let Some(p) = b.config.profile.as_deref().and_then(profiles::find) {
            hint(ui, p.summary);
            for note in p.notes {
                ui.label(RichText::new(format!("• {note}")).small());
            }
            if ui.small_button("Re-apply profile defaults").clicked() {
                b.apply_profile(p);
            }
        } else {
            hint(ui, "Profiles tune the bottle for a specific game (GTA V, RDR2...).");
        }

        // ---- Windows -------------------------------------------------------
        section(ui, "Windows");
        egui::Grid::new("win-grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Windows version");
            egui::ComboBox::from_id_salt("winver")
                .width(220.0)
                .selected_text(b.config.windows_version.label())
                .show_ui(ui, |ui| {
                    for v in WindowsVersion::ALL {
                        ui.selectable_value(&mut b.config.windows_version, v, v.label());
                    }
                });
            ui.end_row();
        });

        // ---- Graphics ------------------------------------------------------
        section(ui, "Graphics");
        let effective = wine::effective_backend(settings, sys, b);
        egui::Grid::new("gfx-grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Graphics backend");
            egui::ComboBox::from_id_salt("backend")
                .width(320.0)
                .selected_text(b.config.graphics.backend.label())
                .show_ui(ui, |ui| {
                    for bk in Backend::ALL {
                        let avail = bk.availability(settings, sys);
                        let text = match &avail {
                            Ok(()) => bk.label().to_string(),
                            Err(why) => format!("{} ({why})", bk.label()),
                        };
                        ui.add_enabled_ui(avail.is_ok(), |ui| {
                            ui.selectable_value(&mut b.config.graphics.backend, bk, text)
                                .on_hover_text(bk.description());
                        });
                    }
                });
            ui.end_row();

            ui.label("");
            ui.vertical(|ui| {
                hint(ui, b.config.graphics.backend.description());
                if b.config.graphics.backend == Backend::Auto {
                    ui.label(RichText::new(format!("On this Mac: {}", effective.label())).small());
                }
            });
            ui.end_row();

            ui.label("Performance HUD");
            ui.checkbox(&mut b.config.graphics.fps_hud, "Always show FPS in games from this bottle")
                .on_hover_text("Apple's Metal Performance HUD: FPS, frame time and GPU memory. The toolbar HUD toggle turns it on for every bottle.");
            ui.end_row();

            ui.label("DLSS");
            ui.add_enabled(
                effective == Backend::D3DMetal,
                egui::Checkbox::new(&mut b.config.graphics.metalfx, "Use MetalFX for DLSS (D3DMetal)"),
            )
            .on_hover_text("Also turn on DLSS in the game's own graphics settings.");
            ui.end_row();

            ui.label("AVX");
            ui.add_enabled(
                sys.at_least(15, 0),
                egui::Checkbox::new(&mut b.config.graphics.advertise_avx, "Advertise AVX to Rosetta 2"),
            )
            .on_hover_text("Needed by some recent games (GTA V Enhanced, RDR2). macOS 15 Sequoia or newer.");
            ui.end_row();
        });
        if let Err(why) = effective.availability(settings, sys) {
            ui.colored_label(WARN, format!("{} can't run here: {why}", effective.label()));
        }

        // ---- Performance ---------------------------------------------------
        section(ui, "Performance");
        let wine = settings.wine_root.as_deref().map(yutea_core::runtime::features).unwrap_or_default();
        ui.add_enabled(wine.msync, egui::Checkbox::new(&mut b.config.msync, "MSync (Mach semaphores)"))
            .on_hover_text("Faster thread synchronisation on macOS. Recommended for games.");
        ui.add_enabled(wine.esync, egui::Checkbox::new(&mut b.config.esync, "ESync"))
            .on_hover_text("Older alternative to MSync. Leave off unless a game needs it.");
        if !wine.msync && !wine.esync {
            hint(ui, "The Wine in use has neither MSync nor ESync, so these have no effect.");
        }
        ui.checkbox(&mut b.config.high_resolution, "High Resolution Mode (Retina)")
            .on_hover_text("Turns off pixel doubling and reports 192 DPI. Sharper, but some apps draw too small. Games usually run faster with it off.");

        // ---- Mouse & keyboard ---------------------------------------------
        section(ui, "Mouse & keyboard");
        if ui.button("🖱 Use external mouse settings").on_hover_text("Force pointer warping for mouse-look and notched wheel scrolling.").clicked() {
            b.config.mouse = MouseSettings::external_mouse();
        }
        egui::Grid::new("mouse-grid").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Mouse warp");
            egui::ComboBox::from_id_salt("warp")
                .width(260.0)
                .selected_text(b.config.mouse.warp_override.label())
                .show_ui(ui, |ui| {
                    for w in WarpOverride::ALL {
                        ui.selectable_value(&mut b.config.mouse.warp_override, w, w.label());
                    }
                });
            ui.end_row();
            ui.label("Scrolling");
            ui.checkbox(&mut b.config.mouse.precise_scrolling, "Precise (trackpad) scrolling")
                .on_hover_text("Turn off for a mouse with a clicky wheel so each notch scrolls once.");
            ui.end_row();
            ui.label("Fullscreen");
            ui.checkbox(&mut b.config.mouse.capture_displays_for_fullscreen, "Capture display in fullscreen")
                .on_hover_text("Gives the game the whole display. Leave off to keep the YUTEA HUD visible.");
            ui.end_row();
            ui.label("Keyboard");
            ui.vertical(|ui| {
                ui.checkbox(&mut b.config.mouse.left_command_is_ctrl, "Left ⌘ acts as Ctrl");
                ui.checkbox(&mut b.config.mouse.right_command_is_ctrl, "Right ⌘ acts as Ctrl");
            });
            ui.end_row();
        });

        ui.add_space(12.0);
        ui.separator();
        hint(ui, "Changes save automatically and are applied to Wine the next time you launch something.");
        if ui.button("Apply to Wine now").clicked() {
            reapply = true;
        }

        let changed = b.config != before;
        if changed {
            self.save_bottle(idx);
        }
        if reapply {
            let ctx = ui.ctx().clone();
            self.act(&ctx, idx, BottleAction::Reapply);
        }
    }
}
