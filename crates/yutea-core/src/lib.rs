//! YUTEA core: bottles, Wine runtimes, graphics backends, launchers and drives.
//!
//! Everything here is plain Rust + the macOS command-line tools that ship with
//! the OS (`cp`, `ditto`, `tar`, `sw_vers`, ...). The GUI and the CLI both sit
//! on top of this crate.

pub mod archive;
pub mod backend;
pub mod bottle;
pub mod components;
pub mod drives;
pub mod fsutil;
pub mod launcher;
pub mod paths;
pub mod profiles;
pub mod registry;
pub mod runtime;
pub mod settings;
pub mod setup;
pub mod steam;
pub mod system;
pub mod wine;

pub use backend::Backend;
pub use bottle::{Bottle, BottleConfig, WindowsVersion};
pub use launcher::Launcher;
pub use settings::Settings;
pub use system::SystemInfo;
