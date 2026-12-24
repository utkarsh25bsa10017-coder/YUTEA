//! Watches the selected bottle in the background: is Steam running, signed
//! in, and are its games installed? Looking this up takes a moment (it asks
//! macOS about running processes), so it never happens while drawing.

use eframe::egui;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use yutea_core::{
    bottle::Bottle,
    launcher,
    steam::{self, GameState, SteamState},
};

#[derive(Clone, PartialEq)]
pub struct Status {
    pub steam_installed: bool,
    pub signed_in: bool,
    pub steam: SteamState,
    /// Steam app id -> state, for every game that has a launcher.
    pub games: BTreeMap<u32, GameState>,
}

impl Status {
    fn read(b: &Bottle) -> Self {
        let games = b
            .config
            .launchers
            .iter()
            .filter(|l| launcher::is_steam(&l.command))
            .filter_map(|l| steam::app_id(&l.args))
            .map(|id| (id, steam::game_state(b, id)))
            .collect();
        Self {
            steam_installed: steam::is_installed(b),
            signed_in: steam::signed_in(b),
            steam: steam::state(&b.dir),
            games,
        }
    }
}

#[derive(Default)]
struct Shared {
    bottle: Option<Bottle>,
    status: Option<(std::path::PathBuf, Status)>,
}

pub struct Watcher {
    shared: Arc<Mutex<Shared>>,
}

impl Watcher {
    pub fn start(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (state, ctx) = (Arc::downgrade(&shared), ctx.clone());
        std::thread::spawn(move || {
            // Ends when the Watcher is gone.
            while let Some(shared) = state.upgrade() {
                let bottle = shared.lock().ok().and_then(|s| s.bottle.clone());
                if let Some(b) = bottle {
                    let new = Some((b.dir.clone(), Status::read(&b)));
                    if let Ok(mut s) = shared.lock() {
                        if s.status != new {
                            s.status = new;
                            ctx.request_repaint();
                        }
                    }
                }
                drop(shared);
                std::thread::sleep(Duration::from_millis(1500));
            }
        });
        Self { shared }
    }

    /// Choose the bottle to watch and get what is known about it.
    pub fn status(&self, b: &Bottle) -> Option<Status> {
        let mut s = self.shared.lock().ok()?;
        if s.bottle.as_ref().is_none_or(|w| w.dir != b.dir || w.config != b.config) {
            s.bottle = Some(b.clone());
        }
        s.status.as_ref().filter(|(dir, _)| *dir == b.dir).map(|(_, st)| st.clone())
    }
}
