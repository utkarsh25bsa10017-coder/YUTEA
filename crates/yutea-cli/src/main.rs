//! `yutea`: command-line companion to the YUTEA app. Mac launcher apps created
//! with "Save Command as a Launcher" call `yutea launch`.

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use yutea_core::{bottle::Bottle, launcher, settings::Settings, system::SystemInfo, wine};

#[derive(Parser)]
#[command(name = "yutea", version, about = "Run Windows programs in YUTEA bottles")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Find or download Wine, DXVK, DXMT and D3DMetal automatically.
    Setup,
    /// Move bottles, Wine and settings into the one YUTEA folder (~/YUTEA/Data).
    Gather,
    /// List bottles and their launchers.
    List,
    /// Create a bottle, optionally with Steam in it.
    Create {
        name: String,
        /// Game profile: gta5-legacy, gta5-enhanced, rdr2, steam or generic.
        #[arg(long, default_value = "steam")]
        profile: String,
        /// Also install Steam.
        #[arg(long)]
        steam: bool,
    },
    /// Start a saved launcher and wait for it to exit.
    Launch {
        #[arg(long)]
        bottle: String,
        /// Launcher id or name.
        #[arg(long)]
        launcher: String,
    },
    /// Run a program in a bottle and wait for it to exit.
    Run {
        #[arg(long)]
        bottle: String,
        /// Windows path (C:\...), Mac path, or built-in program (winecfg, regedit...).
        command: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Stop every program running in a bottle (Steam is closed properly first).
    Kill {
        #[arg(long)]
        bottle: String,
    },
    /// Print the environment Wine starts with for a bottle.
    Env {
        #[arg(long)]
        bottle: String,
    },
    /// Turn the in-game FPS HUD on or off for future launches.
    Hud {
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },
}

/// Print how the program ended and exit with its code.
fn report_exit(f: &launcher::Finished) -> ! {
    match f.summary() {
        Ok(msg) => {
            println!("{msg}");
            std::process::exit(if f.steam_running { 0 } else { f.status.code().unwrap_or(0) });
        }
        Err(e) => {
            eprintln!("{e:#}");
            std::process::exit(f.status.code().unwrap_or(1));
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let settings = Settings::load();
    let sys = SystemInfo::detect();
    match cli.cmd {
        Cmd::Setup => {
            let mut s = settings;
            let steps = yutea_core::setup::run(&mut s, &sys, &mut |m: &str| println!("==> {m}"));
            if steps.is_empty() {
                println!("Everything is already set up.");
            }
            for step in steps {
                let mark = match step.outcome {
                    yutea_core::setup::Outcome::Done => "✔",
                    yutea_core::setup::Outcome::Info => "ℹ",
                    yutea_core::setup::Outcome::Failed => "✖",
                };
                println!("{mark} {}", step.message);
            }
        }
        Cmd::Gather => {
            let to = yutea_core::setup::gather()?;
            println!("Everything is now in {}", to.display());
        }
        Cmd::List => {
            for b in Bottle::all() {
                let backend = wine::effective_backend(&settings, &sys, &b);
                println!("{}  [{} · {}]", b.config.name, b.config.windows_version.wine_id(), backend.label());
                for l in &b.config.launchers {
                    println!("    {}  (id {})  {} {}", l.name, l.id, l.command, l.args);
                }
            }
        }
        Cmd::Create { name, profile, steam } => {
            let Some(p) = yutea_core::profiles::find(&profile) else {
                bail!("no profile \"{profile}\"");
            };
            let mut b = Bottle::create(&name, p.windows, Some(p), &settings.library_dir)?;
            println!("==> Setting up Windows");
            wine::init_bottle(&settings, &sys, &b)?;
            if steam {
                println!("==> Installing Steam");
                yutea_core::steam::install(&settings, &sys, &mut b)?;
            }
            println!("Created \"{}\"", b.config.name);
        }
        Cmd::Launch { bottle, launcher: key } => {
            let b = Bottle::find(&bottle)?;
            let Some(l) = b.launcher(&key).cloned() else {
                bail!("bottle \"{}\" has no launcher \"{key}\"", b.config.name);
            };
            let finished = launcher::run_launcher(&settings, &sys, &b, &l)?;
            report_exit(&finished);
        }
        Cmd::Run { bottle, command, args } => {
            let b = Bottle::find(&bottle)?;
            let finished = launcher::run(&settings, &sys, &b, "cli", &command, &args, None, &Default::default())?;
            report_exit(&finished);
        }
        Cmd::Kill { bottle } => {
            let b = Bottle::find(&bottle)?;
            yutea_core::steam::stop_bottle(&settings, &sys, &b)?;
        }
        Cmd::Env { bottle } => {
            let b = Bottle::find(&bottle)?;
            let backend = wine::effective_backend(&settings, &sys, &b);
            for (k, v) in wine::environment(&settings, &sys, &b, backend) {
                println!("{k}={v}");
            }
        }
        Cmd::Hud { state } => {
            let mut s = settings;
            s.hud_enabled = state == "on";
            s.save()?;
            println!("In-game FPS HUD {} for new launches.", if s.hud_enabled { "on" } else { "off" });
        }
    }
    Ok(())
}
