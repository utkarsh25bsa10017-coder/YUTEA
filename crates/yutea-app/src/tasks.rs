//! Background jobs (creating bottles, installing Steam, running games) so the
//! window never freezes.

use eframe::egui;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

pub struct Done {
    pub message: String,
    /// Select this bottle when the job finishes.
    pub select: Option<PathBuf>,
}

impl Done {
    pub fn msg(m: impl Into<String>) -> Self {
        Self { message: m.into(), select: None }
    }

    pub fn select(dir: PathBuf, m: impl Into<String>) -> Self {
        Self { message: m.into(), select: Some(dir) }
    }
}

struct Finished {
    id: u64,
    label: String,
    result: Result<Done, String>,
}

pub struct Tasks {
    tx: Sender<Finished>,
    rx: Receiver<Finished>,
    next: u64,
    pub running: BTreeMap<u64, String>,
    /// Newest first: (succeeded, message).
    pub log: VecDeque<(bool, String)>,
}

impl Tasks {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, next: 0, running: BTreeMap::new(), log: VecDeque::new() }
    }

    pub fn spawn<F>(&mut self, ctx: &egui::Context, label: impl Into<String>, job: F)
    where
        F: FnOnce() -> anyhow::Result<Done> + Send + 'static,
    {
        let id = self.next;
        self.next += 1;
        let label = label.into();
        self.running.insert(id, label.clone());
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = job().map_err(|e| format!("{e:#}"));
            let _ = tx.send(Finished { id, label, result });
            ctx.request_repaint();
        });
    }

    pub fn note(&mut self, ok: bool, msg: impl Into<String>) {
        self.log.push_front((ok, msg.into()));
        self.log.truncate(100);
    }

    /// Collect finished jobs. Returns one entry per finished job with the
    /// bottle it wants selected (if any).
    pub fn poll(&mut self) -> Vec<Option<PathBuf>> {
        let mut out = Vec::new();
        while let Ok(f) = self.rx.try_recv() {
            self.running.remove(&f.id);
            match f.result {
                Ok(done) => {
                    let msg = if done.message.is_empty() {
                        format!("✔ {}", f.label)
                    } else {
                        format!("✔ {}: {}", f.label, done.message)
                    };
                    self.note(true, msg);
                    out.push(done.select);
                }
                Err(e) => {
                    self.note(false, format!("✖ {}: {e}", f.label));
                    out.push(None);
                }
            }
        }
        out
    }
}
