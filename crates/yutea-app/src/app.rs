//! Main window: toolbar, bottle list, bottle pages and status bar.

use crate::hotkey::HudHotkey;
use crate::hud::Hud;
use crate::tasks::{Done, Tasks};
use crate::theme::MUTED;
use crate::watch::{Status, Watcher};
use crate::ui::dialogs::{NewBottleForm, RunCommandForm};
use eframe::egui::{self, Align, Color32, Layout, RichText};
use std::path::PathBuf;
use yutea_core::{
    archive, bottle::Bottle, fsutil, launcher::Launcher, settings::Settings, setup, steam,
    system::SystemInfo, wine,
};

pub const ACCENT: Color32 = Color32::from_rgb(118, 185, 0);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(58, 102, 20);
pub const WARN: Color32 = Color32::from_rgb(242, 201, 76);
pub const BAD: Color32 = Color32::from_rgb(235, 87, 87);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Launchers,
    Settings,
    Advanced,
    Drives,
    Actions,
    ControlPanel,
    Logs,
}

impl Tab {
    pub const ALL: [(Tab, &'static str); 7] = [
        (Tab::Launchers, "Launchers"),
        (Tab::Settings, "Settings"),
        (Tab::Advanced, "Advanced Settings"),
        (Tab::Drives, "Drives"),
        (Tab::Actions, "Bottle Actions"),
        (Tab::ControlPanel, "Control Panel"),
        (Tab::Logs, "Logs"),
    ];
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BottleAction {
    OpenC,
    RunCommand,
    InstallSteam,
    QuitSteam,
    Reboot,
    KillAll,
    Rename,
    Duplicate,
    Export,
    Delete,
    Reapply,
}

#[derive(Default)]
pub struct UiState {
    pub new_bottle: Option<NewBottleForm>,
    pub run_command: Option<RunCommandForm>,
    pub rename: Option<String>,
    pub confirm_delete: bool,
    pub components_open: bool,
    pub edit_launcher: Option<Launcher>,
    /// Raw config editor buffer for the bottle at this path.
    pub toml_buffer: Option<(PathBuf, String)>,
    pub toml_error: Option<String>,
    pub new_env: (String, String),
    pub new_dll: (String, String),
    pub log_view: Option<(PathBuf, String)>,
    pub hotkey_text: String,
}

pub struct YuteaApp {
    pub(crate) settings: Settings,
    pub(crate) sys: SystemInfo,
    pub(crate) bottles: Vec<Bottle>,
    pub(crate) selected: Option<PathBuf>,
    pub(crate) tab: Tab,
    pub(crate) tasks: Tasks,
    pub(crate) hud: Hud,
    pub(crate) watcher: Watcher,
    pub(crate) hotkey: Option<HudHotkey>,
    pub(crate) hotkey_status: String,
    pub(crate) ui: UiState,
    /// Automatic component setup is running.
    pub(crate) setting_up: bool,
}

impl YuteaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        crate::theme::apply(ctx);
        let _ = yutea_core::paths::ensure_dirs();
        let settings = Settings::load();
        let sys = SystemInfo::detect();
        let bottles = Bottle::all();
        let selected = bottles.first().map(|b| b.dir.clone());
        let (hotkey, hotkey_status) = match HudHotkey::register(ctx, &settings.hud_hotkey) {
            Ok(h) => (Some(h), format!("Shortcut active: {}", settings.hud_hotkey)),
            Err(e) => (None, format!("Shortcut not active: {e:#}")),
        };
        let mut hud = Hud::new();
        hud.set_visible(settings.hud_enabled);
        let ui = UiState {
            hotkey_text: settings.hud_hotkey.clone(),
            ..Default::default()
        };
        let needs_setup = setup::needed(&settings, &sys);
        let mut app = Self {
            settings,
            sys,
            bottles,
            selected,
            tab: Tab::Launchers,
            tasks: Tasks::new(),
            hud,
            watcher: Watcher::start(ctx),
            hotkey,
            hotkey_status,
            ui,
            setting_up: false,
        };
        if needs_setup {
            app.start_auto_setup(ctx);
        }
        app
    }

    /// Download / find / import every missing component in the background.
    pub(crate) fn start_auto_setup(&mut self, ctx: &egui::Context) {
        if self.setting_up {
            return;
        }
        self.setting_up = true;
        let sys = self.sys.clone();
        self.tasks.spawn_progress(ctx, "Setting up YUTEA", move |progress| {
            let mut settings = Settings::load();
            let steps = setup::run(&mut settings, &sys, &mut |m: &str| progress.set(&format!("Setting up: {m}…")));
            let failed = steps.iter().filter(|s| s.outcome == setup::Outcome::Failed).count();
            let mut done = Done::msg(if steps.is_empty() {
                "everything was already set up".to_string()
            } else if failed == 0 {
                "all components ready".to_string()
            } else {
                format!("{failed} step(s) failed, see History")
            });
            done.reload_settings = true;
            done.notes = steps
                .into_iter()
                .map(|s| match s.outcome {
                    setup::Outcome::Done => (true, format!("✔ {}", s.message)),
                    setup::Outcome::Info => (true, format!("ℹ {}", s.message)),
                    setup::Outcome::Failed => (false, format!("✖ {}", s.message)),
                })
                .collect();
            Ok(done)
        });
    }

    /// What Steam and its games are doing in a bottle, once known.
    pub(crate) fn status(&self, idx: usize) -> Option<Status> {
        self.watcher.status(&self.bottles[idx])
    }

    pub(crate) fn sel(&self) -> Option<usize> {
        let dir = self.selected.as_ref()?;
        self.bottles.iter().position(|b| &b.dir == dir)
    }

    pub(crate) fn reload_bottles(&mut self) {
        self.bottles = Bottle::all();
        if self.sel().is_none() {
            self.selected = self.bottles.first().map(|b| b.dir.clone());
        }
    }

    pub(crate) fn save_bottle(&mut self, idx: usize) {
        if let Err(e) = self.bottles[idx].save() {
            self.tasks.note(false, format!("Could not save bottle: {e:#}"));
        }
    }

    pub(crate) fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.tasks.note(false, format!("Could not save preferences: {e:#}"));
        }
    }

    pub(crate) fn toggle_hud(&mut self) {
        self.settings.hud_enabled = !self.settings.hud_enabled;
        self.hud.set_visible(self.settings.hud_enabled);
        self.save_settings();
    }

    /// Path of the `yutea` command-line tool bundled next to the app.
    pub(crate) fn cli_path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("yutea")))
            .unwrap_or_else(|| PathBuf::from("yutea"))
    }

    fn snapshot(&self, idx: usize) -> (Settings, SystemInfo, Bottle) {
        (self.settings.clone(), self.sys.clone(), self.bottles[idx].clone())
    }

    pub(crate) fn launch(&mut self, ctx: &egui::Context, idx: usize, launcher: Launcher) {
        let (s, sys, b) = self.snapshot(idx);
        let label = format!("{} ({})", launcher.name, b.config.name);
        self.tasks.spawn(ctx, label, move || {
            let finished = yutea_core::launcher::run_launcher(&s, &sys, &b, &launcher)?;
            Ok(Done::msg(finished.summary()?))
        });
    }

    /// Run a program or file once without saving a launcher.
    pub(crate) fn run_once(&mut self, ctx: &egui::Context, idx: usize, name: &str, command: String, args: Vec<String>) {
        let (s, sys, b) = self.snapshot(idx);
        let label = format!("{name} ({})", b.config.name);
        let name = name.to_string();
        self.tasks.spawn(ctx, label, move || {
            let finished = yutea_core::launcher::run(
                &s, &sys, &b, &name, &command, &args, None, &Default::default(),
            )?;
            Ok(Done::msg(finished.summary()?))
        });
    }

    pub(crate) fn act(&mut self, ctx: &egui::Context, idx: usize, action: BottleAction) {
        let (s, sys, b) = self.snapshot(idx);
        let name = b.config.name.clone();
        match action {
            BottleAction::OpenC => {
                if let Err(e) = fsutil::open_path(&b.drive_c()) {
                    self.tasks.note(false, format!("{e:#}"));
                }
            }
            BottleAction::RunCommand => self.ui.run_command = Some(RunCommandForm::default()),
            BottleAction::InstallSteam => {
                let mut b = b;
                self.tasks.spawn(ctx, format!("Installing Steam in {name}"), move || {
                    steam::install(&s, &sys, &mut b)?;
                    Ok(Done::msg("installed. Launch it from Launchers."))
                });
            }
            BottleAction::QuitSteam => {
                self.tasks.spawn(ctx, format!("Quitting Steam in {name}"), move || {
                    steam::shutdown(&s, &sys, &b)?;
                    Ok(Done::msg("Steam closed"))
                });
            }
            BottleAction::Reboot => {
                self.tasks.spawn(ctx, format!("Simulating reboot of {name}"), move || {
                    let ctx = wine::context(&s, &sys, &b)?;
                    ctx.run_wait("wineboot", ["wineboot", "-r"])?;
                    Ok(Done::msg(""))
                });
            }
            BottleAction::KillAll => {
                self.tasks.spawn(ctx, format!("Stopping programs in {name}"), move || {
                    steam::stop_bottle(&s, &sys, &b)?;
                    Ok(Done::msg(""))
                });
            }
            BottleAction::Rename => self.ui.rename = Some(name),
            BottleAction::Duplicate => {
                self.tasks.spawn(ctx, format!("Duplicating {name}"), move || {
                    let _ = steam::stop_bottle(&s, &sys, &b);
                    let copy = b.duplicate()?;
                    Ok(Done::select(copy.dir.clone(), format!("created {}", copy.config.name)))
                });
            }
            BottleAction::Export => {
                let file = rfd::FileDialog::new()
                    .set_file_name(format!("{name}.{}", archive::EXTENSION))
                    .save_file();
                if let Some(dest) = file {
                    self.tasks.spawn(ctx, format!("Exporting {name}"), move || {
                        let _ = steam::stop_bottle(&s, &sys, &b);
                        archive::export(&b, &dest)?;
                        Ok(Done::msg(format!("saved to {}", dest.display())))
                    });
                }
            }
            BottleAction::Delete => self.ui.confirm_delete = true,
            BottleAction::Reapply => {
                self.tasks.spawn(ctx, format!("Applying settings to {name}"), move || {
                    wine::apply_settings(&s, &sys, &b, true)?;
                    Ok(Done::msg(""))
                });
            }
        }
    }

    pub(crate) fn restore_archive(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .add_filter("YUTEA bottle", &[archive::EXTENSION])
            .pick_file();
        if let Some(file) = picked {
            self.tasks.spawn(ctx, "Restoring bottle", move || {
                let b = archive::restore(&file)?;
                Ok(Done::select(b.dir.clone(), format!("restored {}", b.config.name)))
            });
        }
    }

    fn top_bar(&mut self, ctx: &egui::Context) {
        let idx = self.sel();
        let mut action: Option<BottleAction> = None;
        let mut install_file: Option<PathBuf> = None;
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("YUTEA").size(22.0).strong().color(ACCENT));
                ui.separator();
                if ui.button("➕ New Bottle").clicked() {
                    self.ui.new_bottle = Some(NewBottleForm::default());
                }
                ui.add_enabled_ui(idx.is_some(), |ui| {
                    if ui.button("▶ Run Command…").clicked() {
                        action = Some(BottleAction::RunCommand);
                    }
                    ui.menu_button("⬇ Install Software", |ui| {
                        if ui.button("Steam").clicked() {
                            action = Some(BottleAction::InstallSteam);
                            ui.close_menu();
                        }
                        if ui.button("Installer file (.exe / .msi)…").clicked() {
                            install_file = rfd::FileDialog::new()
                                .add_filter("Windows installer", &["exe", "msi"])
                                .pick_file();
                            ui.close_menu();
                        }
                    });
                    if ui.button("⏹ Kill All").on_hover_text("Stop every program in this bottle").clicked() {
                        action = Some(BottleAction::KillAll);
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("⚙ Components").clicked() {
                        self.ui.components_open = true;
                    }
                    let mut on = self.settings.hud_enabled;
                    let hint = format!("Performance HUD + in-game FPS ({})", self.settings.hud_hotkey);
                    if ui.toggle_value(&mut on, "📊 HUD").on_hover_text(hint).changed() {
                        self.toggle_hud();
                    }
                });
            });
            ui.add_space(5.0);
        });
        if let Some(i) = idx {
            if let Some(a) = action {
                self.act(ctx, i, a);
            }
            if let Some(file) = install_file {
                let cmd = file.to_string_lossy().to_string();
                self.run_once(ctx, i, "Installer", cmd, vec![]);
            }
        }
    }

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if self.tasks.is_busy() {
                    busy_dots(ui);
                    ui.label(self.tasks.running_labels().join(" · "));
                } else if let Some((ok, msg)) = self.tasks.log.front() {
                    let first = msg.lines().next().unwrap_or_default();
                    // Leave room for the text on the right.
                    let width = (ui.available_width() - 330.0).max(120.0);
                    ui.allocate_ui(egui::vec2(width, 20.0), |ui| {
                        let text = RichText::new(first).color(if *ok { ACCENT } else { BAD });
                        ui.add(egui::Label::new(text).truncate()).on_hover_text(msg.as_str());
                    });
                } else {
                    ui.label(RichText::new("Ready").color(MUTED));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.menu_button("History", |ui| {
                        ui.set_max_width(600.0);
                        if self.tasks.log.is_empty() {
                            ui.label("Nothing yet");
                        }
                        for (ok, msg) in self.tasks.log.iter().take(30) {
                            ui.colored_label(if *ok { ACCENT } else { BAD }, msg.as_str());
                        }
                    });
                    ui.label(RichText::new(self.sys.summary()).small().color(MUTED));
                });
            });
        });
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let mut select: Option<PathBuf> = None;
        let mut pending: Option<(usize, BottleAction)> = None;
        let mut restore = false;
        egui::SidePanel::left("bottles")
            .resizable(true)
            .default_width(230.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.heading("Bottles");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("➕").on_hover_text("New bottle").clicked() {
                            self.ui.new_bottle = Some(NewBottleForm::default());
                        }
                    });
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("bottle-list")
                    .max_height(ui.available_height() - 44.0)
                    .show(ui, |ui| {
                        if self.bottles.is_empty() {
                            ui.label(RichText::new("No bottles yet.").weak());
                        }
                        for (i, b) in self.bottles.iter().enumerate() {
                            let selected = self.selected.as_ref() == Some(&b.dir);
                            let icon = if b.is_initialized() { "●" } else { "○" };
                            let r = ui.add_sized(
                                [ui.available_width(), 34.0],
                                egui::SelectableLabel::new(
                                    selected,
                                    RichText::new(format!("{icon}  {}", b.config.name)).size(15.0),
                                ),
                            );
                            if r.clicked() {
                                select = Some(b.dir.clone());
                            }
                            r.context_menu(|ui| {
                                for (label, a) in [
                                    ("Open C: Drive", BottleAction::OpenC),
                                    ("Run Command…", BottleAction::RunCommand),
                                    ("Install Steam", BottleAction::InstallSteam),
                                    ("Kill All Processes", BottleAction::KillAll),
                                    ("Rename…", BottleAction::Rename),
                                    ("Duplicate", BottleAction::Duplicate),
                                    ("Export to Archive…", BottleAction::Export),
                                    ("Delete…", BottleAction::Delete),
                                ] {
                                    if ui.button(label).clicked() {
                                        select = Some(b.dir.clone());
                                        pending = Some((i, a));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                    });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(4.0);
                    if ui.button("📥 Import Bottle Archive…").clicked() {
                        restore = true;
                    }
                });
            });
        if let Some(dir) = select {
            if self.selected.as_ref() != Some(&dir) {
                self.ui.toml_buffer = None;
                self.ui.log_view = None;
            }
            self.selected = Some(dir);
        }
        if let Some((i, a)) = pending {
            self.act(ctx, i, a);
        }
        if restore {
            self.restore_archive(ctx);
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, idx: usize) {
        let b = &self.bottles[idx];
        let chosen = b.config.graphics.backend;
        let effective = wine::effective_backend(&self.settings, &self.sys, b);
        let mut action = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(&b.config.name).size(24.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("📂 Open C: Drive").clicked() {
                    action = Some(BottleAction::OpenC);
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            let chip = |ui: &mut egui::Ui, text: String, color: Color32| {
                ui.label(
                    RichText::new(format!(" {text} "))
                        .small()
                        .color(color)
                        .background_color(crate::theme::LINE),
                );
            };
            chip(ui, b.config.windows_version.label().to_string(), Color32::LIGHT_GRAY);
            let gfx = if chosen == yutea_core::Backend::Auto {
                format!("Graphics: Auto → {}", effective.label())
            } else {
                format!("Graphics: {}", chosen.label())
            };
            let ok = effective.availability(&self.settings, &self.sys).is_ok();
            chip(ui, gfx, if ok { ACCENT } else { BAD });
            // Only what the Wine in use really does.
            let wine = self.settings.wine_root.as_deref().map(yutea_core::runtime::features).unwrap_or_default();
            if b.config.msync && wine.msync {
                chip(ui, "MSync".into(), Color32::LIGHT_GRAY);
            }
            if b.config.esync && wine.esync {
                chip(ui, "ESync".into(), Color32::LIGHT_GRAY);
            }
            if b.config.graphics.fps_hud || self.settings.hud_enabled {
                chip(ui, "FPS HUD".into(), Color32::LIGHT_GRAY);
            }
            if let Some(p) = b.config.profile.as_deref().and_then(yutea_core::profiles::find) {
                chip(ui, format!("Tuned for {}", p.name), Color32::LIGHT_BLUE);
                if p.backend == yutea_core::Backend::D3DMetal && effective != p.backend {
                    chip(ui, "This game needs DirectX 12, which YUTEA's current Wine can't run".into(), WARN);
                }
            }
            if !b.is_initialized() {
                chip(ui, "Windows not set up yet".into(), WARN);
            }
        });
        if let Some(a) = action {
            let ctx = ui.ctx().clone();
            self.act(&ctx, idx, a);
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        ui.add_space(60.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Welcome to YUTEA").size(30.0).strong().color(ACCENT));
            ui.label("Run Windows games and apps on your Mac.");
            ui.add_space(20.0);
            let wine_ok = yutea_core::components::ok(yutea_core::components::Component::Wine, &self.settings);
            if self.setting_up {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("YUTEA is downloading and setting up Wine and the graphics components. This takes a few minutes the first time.");
                });
                ui.add_space(10.0);
            } else if !wine_ok {
                ui.colored_label(WARN, "Wine isn't set up yet.");
                if ui.button("⟳ Set up automatically").clicked() {
                    let ctx = ui.ctx().clone();
                    self.start_auto_setup(&ctx);
                }
                ui.add_space(10.0);
            }
            if ui
                .add(egui::Button::new(RichText::new("➕ Create your first bottle").size(17.0)).fill(ACCENT_DARK))
                .clicked()
            {
                self.ui.new_bottle = Some(NewBottleForm::default());
            }
        });
    }

    fn central(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(idx) = self.sel() else {
                self.welcome(ui);
                return;
            };
            self.header(ui, idx);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, name) in Tab::ALL {
                    ui.selectable_value(&mut self.tab, tab, RichText::new(name).size(14.5));
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("page")
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Launchers => self.page_launchers(ui, idx),
                    Tab::Settings => self.page_settings(ui, idx),
                    Tab::Advanced => self.page_advanced(ui, idx),
                    Tab::Drives => self.page_drives(ui, idx),
                    Tab::Actions => self.page_actions(ui, idx),
                    Tab::ControlPanel => self.page_control_panel(ui, idx),
                    Tab::Logs => self.page_logs(ui, idx),
                });
        });
    }
}

impl eframe::App for YuteaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let finished = self.tasks.poll();
        if !finished.is_empty() {
            self.reload_bottles();
            for done in finished {
                if let Some(dir) = done.select {
                    self.selected = Some(dir);
                    self.ui.toml_buffer = None;
                }
                if done.reload_settings {
                    let hud_on = self.settings.hud_enabled;
                    self.settings = Settings::load();
                    self.settings.hud_enabled = hud_on;
                    self.setting_up = false;
                }
            }
        }
        if self.hotkey.as_ref().is_some_and(|h| h.pressed()) {
            self.toggle_hud();
        }
        // Mouse "back" button returns to the launchers page.
        if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
            self.tab = Tab::Launchers;
        }

        self.top_bar(ctx);
        self.status_bar(ctx);
        self.sidebar(ctx);
        self.central(ctx);
        self.dialogs(ctx);
        self.hud.show(ctx, &self.settings);

        // Finished jobs and new progress text ask for a redraw themselves.
        if self.tasks.is_busy() && ctx.input(|i| i.focused) {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
    }
}

/// Shows that a job is running. A game counts as a job for as long as it's
/// open, so this moves twice a second at most: egui's spinner redraws the
/// window nonstop, which takes processor and graphics power from the game.
fn busy_dots(ui: &mut egui::Ui) {
    let lit = (ui.input(|i| i.time) * 2.0) as usize % 3;
    for n in 0..3 {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(5.0, 12.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 2.5, if n == lit { ACCENT } else { MUTED });
    }
}
