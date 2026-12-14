//! What runs the game. One variant per runtime, and each one's own module
//! holds everything that is particular to it.

pub mod larp;

use crate::{config::Entry, game, net::Asset};
use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Child,
};

/// Environment variables by name.
pub type Vars = BTreeMap<String, String>;

/// A script to run: `bash script args`, with `env` added to the environment.
pub struct Plan<'a> {
    pub script: PathBuf,
    pub args: Vec<&'a Path>,
    pub env: Vec<(String, String)>,
    /// Set over the player's `linux.env`, which would win over `env`.
    pub overlay: Vars,
    /// Run under `gamemoderun`.
    pub gamemode: bool,
    /// Where the game's stderr is kept.
    pub crash_log: Option<PathBuf>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    #[default]
    Larp,
    /// Not supported yet: listed, never picked.
    Vodka,
}

/// The newest release of a channel; the list is newest first.
pub fn pick(releases: &[Asset], prerelease: bool) -> Option<&Asset> {
    releases.iter().find(|a| a.prerelease == prerelease)
}

const SOON: &str = "Vodka is not supported yet";

impl Runtime {
    pub const ALL: [Self; 2] = [Self::Larp, Self::Vodka];

    pub fn name(self) -> &'static str {
        match self {
            Self::Larp => "LARP",
            Self::Vodka => "Vodka",
        }
    }

    pub fn available(self) -> bool {
        matches!(self, Self::Larp)
    }

    /// Whether `dir` holds this runtime.
    pub fn is_dir(self, dir: &Path) -> bool {
        match self {
            Self::Larp => larp::is_dir(dir),
            Self::Vodka => false,
        }
    }

    /// This runtime's folders under `home`, the most recently built first.
    pub fn detect(self, home: &Path) -> Vec<PathBuf> {
        match self {
            Self::Larp => larp::detect(home),
            Self::Vodka => Vec::new(),
        }
    }

    /// Paths of the game that this runtime's own files name.
    pub fn game_hints(self, dirs: &[&Path], linux_env: &Vars, home: &Path) -> Vec<PathBuf> {
        match self {
            Self::Larp => larp::game_hints(dirs, linux_env, home),
            Self::Vodka => Vec::new(),
        }
    }

    /// `dir` or the folder just inside it that holds this runtime.
    pub fn find_dir(self, dir: &Path) -> Option<PathBuf> {
        match self {
            Self::Larp => larp::find_dir(dir),
            Self::Vodka => None,
        }
    }

    pub fn releases(self) -> Result<Vec<Asset>> {
        match self {
            Self::Larp => larp::releases(),
            Self::Vodka => bail!(SOON),
        }
    }

    pub fn install(
        self,
        asset: &Asset,
        root: &Path,
        progress: &mut dyn FnMut(u64),
    ) -> Result<PathBuf> {
        match self {
            Self::Larp => larp::install(asset, root, progress),
            Self::Vodka => bail!(SOON),
        }
    }

    /// Whether the game is up, whoever started it.
    pub fn running(self) -> bool {
        match self {
            Self::Larp => larp::running(),
            Self::Vodka => false,
        }
    }

    /// What `play` would run, without running it.
    pub fn plan<'a>(
        self,
        dir: &Path,
        game_exe: &'a Path,
        entry: &Entry,
        data: Option<&Path>,
    ) -> Result<Plan<'a>> {
        match self {
            Self::Larp => Ok(larp::plan(dir, game_exe, entry, data)),
            Self::Vodka => bail!(SOON),
        }
    }

    pub fn play(
        self,
        dir: &Path,
        game_exe: &Path,
        entry: &Entry,
        data: Option<&Path>,
        log: &Path,
    ) -> Result<Child> {
        let mut plan = self.plan(dir, game_exe, entry, data)?;
        if !plan.overlay.is_empty() {
            let kept = log.parent().unwrap_or(Path::new("."));
            let config = larp::env::write_overlay(kept, &plan.overlay)?;
            plan.env.push(("LARP_LINUX_CONFIG".to_owned(), config.display().to_string()));
        }
        let crash = plan.crash_log.as_deref();
        game::spawn(&plan.script, &plan.args, &plan.env, log, plan.gamemode, crash)
    }

    pub fn setup(
        self,
        dir: &Path,
        entry: &Entry,
        data: Option<&Path>,
        log: &Path,
    ) -> Result<Child> {
        match self {
            Self::Larp => larp::setup(dir, entry, data, log),
            Self::Vodka => bail!(SOON),
        }
    }
}
