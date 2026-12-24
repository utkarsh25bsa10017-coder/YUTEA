//! Pages of the bottle view and the dialogs.

pub mod advanced;
pub mod components;
pub mod dialogs;
pub mod drives;
pub mod launchers;
pub mod pages;
pub mod settings;

use eframe::egui::{self, RichText};

/// Section title used on every page.
pub fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).size(16.0).strong());
    ui.add_space(2.0);
}

/// Small grey explanation text.
pub fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(crate::theme::MUTED));
}
