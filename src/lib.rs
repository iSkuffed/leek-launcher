//! Everything the launcher does that is not drawing.

/// The name shown in the window and on screen. The crate and binary name is
/// `name` in `Cargo.toml`.
pub const NAME: &str = "Leek Launcher";
pub const SUBTITLE: &str =
    "unofficial GTA VI PC launcher · not affiliated with Rockstar or any runtime project";
pub const ABOUT: &str = "Each runtime is made by its own team.";
/// The package name: folder names, app id and `User-Agent`.
pub const ID: &str = env!("CARGO_PKG_NAME");

pub mod buildwatch;
pub mod config;
pub mod detect;
pub mod game;
pub mod history;
pub mod host;
pub mod net;
pub mod portwatch;
pub mod report;
pub mod runtime;
pub mod update;
