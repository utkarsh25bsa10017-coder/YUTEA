//! Global keyboard shortcut that toggles the HUD, even while a game has focus.

use eframe::egui;

#[cfg(target_os = "macos")]
mod imp {
    use super::egui;
    use anyhow::{anyhow, Result};
    use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
    use std::sync::mpsc::{channel, Receiver};

    pub struct HudHotkey {
        manager: GlobalHotKeyManager,
        current: HotKey,
        rx: Receiver<u32>,
    }

    impl HudHotkey {
        /// Must be called on the main thread.
        pub fn register(ctx: &egui::Context, spec: &str) -> Result<Self> {
            let manager = GlobalHotKeyManager::new().map_err(|e| anyhow!("{e}"))?;
            let current: HotKey = spec.parse().map_err(|e| anyhow!("bad shortcut \"{spec}\": {e:?}"))?;
            manager.register(current).map_err(|e| anyhow!("{e}"))?;
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
                if ev.state == HotKeyState::Pressed {
                    let _ = tx.send(ev.id);
                    ctx.request_repaint();
                }
            }));
            Ok(Self { manager, current, rx })
        }

        pub fn change(&mut self, spec: &str) -> Result<()> {
            let next: HotKey = spec.parse().map_err(|e| anyhow!("bad shortcut \"{spec}\": {e:?}"))?;
            let _ = self.manager.unregister(self.current);
            if let Err(e) = self.manager.register(next) {
                let _ = self.manager.register(self.current);
                return Err(anyhow!("{e}"));
            }
            self.current = next;
            Ok(())
        }

        pub fn pressed(&self) -> bool {
            let mut hit = false;
            while let Ok(id) = self.rx.try_recv() {
                hit |= id == self.current.id();
            }
            hit
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::egui;
    use anyhow::{bail, Result};

    pub struct HudHotkey;

    impl HudHotkey {
        pub fn register(_ctx: &egui::Context, _spec: &str) -> Result<Self> {
            bail!("global shortcuts are only supported on macOS")
        }

        pub fn change(&mut self, _spec: &str) -> Result<()> {
            Ok(())
        }

        pub fn pressed(&self) -> bool {
            false
        }
    }
}

pub use imp::HudHotkey;
