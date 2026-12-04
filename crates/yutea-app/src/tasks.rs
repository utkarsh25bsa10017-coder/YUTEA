//! Background jobs (setup, creating bottles, installing Steam, running games)
//! so the window never freezes.

use eframe::egui;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Done {
    pub message: String,
    /// Select this bottle when the job finishes.
    pub select: Option<PathBuf>,
    /// Preferences were changed on disk; reload them.
    pub reload_settings: bool,
    /// Extra lines for the history: (succeeded, text).
    pub notes: Vec<(bool, String)>,
}

impl Done {
    pub fn msg(m: impl Into<String>) -> Self {
        Self { message: m.into(), ..Default::default() }
    }

    pub fn select(dir: PathBuf, m: impl Into<String>) -> Self {
        Self { message: m.into(), select: Some(dir), ..Default::default() }
    }
}

/// Lets a running job change the text shown in the status bar.
#[derive(Clone)]
pub struct Progress {
    label: Arc<Mutex<String>>,
    ctx: egui::Context,
}

impl Progress {
    pub fn set(&self, text: &str) {
        if let Ok(mut l) = self.label.lock() {
            *l = text.to_string();
        }
        self.ctx.request_repaint();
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
    running: BTreeMap<u64, Arc<Mutex<String>>>,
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
        self.spawn_progress(ctx, label, move |_| job());
    }

    pub fn spawn_progress<F>(&mut self, ctx: &egui::Context, label: impl Into<String>, job: F)
    where
        F: FnOnce(Progress) -> anyhow::Result<Done> + Send + 'static,
    {
        let id = self.next;
        self.next += 1;
        let label = label.into();
        let shared = Arc::new(Mutex::new(label.clone()));
        self.running.insert(id, shared.clone());
        let tx = self.tx.clone();
        let progress = Progress { label: shared, ctx: ctx.clone() };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = job(progress).map_err(|e| format!("{e:#}"));
            let _ = tx.send(Finished { id, label, result });
            ctx.request_repaint();
        });
    }

    pub fn is_busy(&self) -> bool {
        !self.running.is_empty()
    }

    /// Labels of running jobs (with their latest progress text).
    pub fn running_labels(&self) -> Vec<String> {
        self.running
            .values()
            .map(|l| l.lock().map(|s| s.clone()).unwrap_or_default())
            .collect()
    }

    pub fn note(&mut self, ok: bool, msg: impl Into<String>) {
        self.log.push_front((ok, msg.into()));
        self.log.truncate(100);
    }

    /// Collect finished jobs.
    pub fn poll(&mut self) -> Vec<Done> {
        let mut out = Vec::new();
        while let Ok(f) = self.rx.try_recv() {
            self.running.remove(&f.id);
            match f.result {
                Ok(mut done) => {
                    for (ok, n) in std::mem::take(&mut done.notes) {
                        self.note(ok, n);
                    }
                    let msg = if done.message.is_empty() {
                        format!("✔ {}", f.label)
                    } else {
                        format!("✔ {}: {}", f.label, done.message)
                    };
                    self.note(true, msg);
                    out.push(done);
                }
                Err(e) => {
                    self.note(false, format!("✖ {}: {e}", f.label));
                    out.push(Done::default());
                }
            }
        }
        out
    }
}
