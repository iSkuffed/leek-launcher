//! What runs the game. One variant per runtime, and each one's own module
//! holds everything that is particular to it.

pub mod larp;
pub mod vodka;
pub mod vodka_controls;

use crate::{config::Entry, game, net::Asset};
use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Child,
};

/// Environment variables by name.
pub type Vars = BTreeMap<String, String>;

/// A script to run: `bash script args` (PowerShell on Windows), with `env`
/// added to the environment.
pub struct Plan<'a> {
    pub script: PathBuf,
    pub args: Vec<&'a Path>,
    pub env: Vec<(String, String)>,
    /// Set over the player's `linux.env`, which would win over `env`. On
    /// Windows, everything the game gets: it goes through `user.env`.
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
    Vodka,
}

/// The newest release of a channel; the list is newest first.
pub fn pick(releases: &[Asset], prerelease: bool) -> Option<&Asset> {
    releases.iter().find(|a| a.prerelease == prerelease)
}

/// `dir` or the folder just inside it that `is_dir` accepts.
fn find_in(dir: &Path, is_dir: fn(&Path) -> bool) -> Option<PathBuf> {
    if is_dir(dir) {
        return Some(dir.to_owned());
    }
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| is_dir(p))
}

/// Downloads a release and unpacks it into `root/<tag>`, which must not hold a
/// runtime already: an install is never written over.
fn install_into(
    asset: &Asset,
    root: &Path,
    progress: &mut dyn FnMut(u64),
    is_dir: fn(&Path) -> bool,
    unpack: fn(&Path, &Path) -> Result<()>,
) -> Result<PathBuf> {
    let dest = root.join(&asset.tag);
    if let Some(found) = find_in(&dest, is_dir) {
        return Ok(found);
    }
    if dest.exists() {
        bail!(
            "{} exists but does not hold the download; move it away first",
            dest.display()
        );
    }
    std::fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    let archive = root.join(format!("{}.part", asset.name));
    let staging = root.join(format!(".{}.unpacking", asset.tag));
    let result = (|| {
        crate::net::download(asset, &archive, progress)?;
        let _ = std::fs::remove_dir_all(&staging);
        unpack(&archive, &staging)?;
        if find_in(&staging, is_dir).is_none() {
            bail!("{} does not hold what was expected", asset.name);
        }
        std::fs::rename(&staging, &dest)?;
        find_in(&dest, is_dir).context("the unpacked folder vanished")
    })();
    let _ = std::fs::remove_file(&archive);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

impl Runtime {
    #[cfg(not(windows))]
    pub const ALL: [Self; 2] = [Self::Larp, Self::Vodka];
    /// Vodka's package and scripts are for Linux only.
    #[cfg(windows)]
    pub const ALL: [Self; 1] = [Self::Larp];

    pub fn name(self) -> &'static str {
        match self {
            Self::Larp => "LARP",
            Self::Vodka => "Vodka",
        }
    }

    /// The variables of the player's own env file, which only LARP has. On
    /// Windows it is in the runtime's folder, `dir`.
    pub fn linux_env(self, dir: Option<&Path>) -> Vars {
        match self {
            Self::Larp => larp::env::linux_env(dir),
            Self::Vodka => Vars::new(),
        }
    }

    /// The folder that holds `data/<title>/settings.ini`.
    pub fn data_home(self, dir: Option<&Path>, linux_env: &Vars) -> PathBuf {
        match self {
            Self::Larp => larp::env::data_home(linux_env, dir),
            Self::Vodka => vodka::data_home(),
        }
    }

    /// Whether `dir` holds this runtime.
    pub fn is_dir(self, dir: &Path) -> bool {
        match self {
            Self::Larp => larp::is_dir(dir),
            Self::Vodka => vodka::is_dir(dir),
        }
    }

    /// This runtime's folders under `home`, the most recently built first.
    pub fn detect(self, home: &Path) -> Vec<PathBuf> {
        match self {
            Self::Larp => larp::detect(home),
            // a Vodka set up by hand is used only when the player picks it
            Self::Vodka => Vec::new(),
        }
    }

    /// Paths of the game that this runtime's own files name.
    pub fn game_hints(self, dirs: &[&Path], linux_env: &Vars, home: &Path) -> Vec<PathBuf> {
        match self {
            // Vodka's scripts name the game the same way
            Self::Larp | Self::Vodka => larp::game_hints(dirs, linux_env, home),
        }
    }

    /// `dir` or the folder just inside it that holds this runtime.
    pub fn find_dir(self, dir: &Path) -> Option<PathBuf> {
        match self {
            Self::Larp => larp::find_dir(dir),
            Self::Vodka => find_in(dir, vodka::is_dir),
        }
    }

    pub fn releases(self) -> Result<Vec<Asset>> {
        match self {
            Self::Larp => larp::releases(),
            Self::Vodka => vodka::releases(),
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
            Self::Vodka => vodka::install(asset, root, progress),
        }
    }

    /// Whether the game is up, whoever started it.
    pub fn running(self) -> bool {
        match self {
            Self::Larp => larp::running(),
            Self::Vodka => vodka::running(),
        }
    }

    /// Whether the game is up, by this runtime's launcher process or by the
    /// game's own executable name (`game_exe`), whoever started it.
    pub fn game_up(self, game_exe: Option<&Path>) -> bool {
        let main: &[u8] = match self {
            Self::Larp => b"larp.exe",
            Self::Vodka => b"vodka.exe",
        };
        let exe = game_exe.and_then(Path::file_name).map(|n| n.as_encoded_bytes());
        crate::host::any_process(|line| {
            larp::runs(line, main) || exe.is_some_and(|exe| larp::runs(line, exe))
        })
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
            Self::Vodka => Ok(vodka::plan(dir, game_exe, entry, data)),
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
        if cfg!(windows) {
            larp::prepare_windows(dir, game_exe, &plan.overlay)?;
        } else if !plan.overlay.is_empty() {
            let kept = log.parent().unwrap_or(Path::new("."));
            let config = larp::env::write_overlay(kept, &plan.overlay)?;
            plan.env.push(("LARP_LINUX_CONFIG".to_owned(), config.display().to_string()));
        }
        let crash = plan.crash_log.as_deref();
        game::spawn(&plan.script, &plan.args, &plan.env, log, plan.gamemode, crash)
    }

    /// The log the game writes of its own, apart from the launch script's
    /// output: only LARP's Windows package keeps one.
    pub fn game_log(self, dir: &Path) -> Option<PathBuf> {
        (cfg!(windows) && self == Self::Larp).then(|| dir.join(larp::GAME_LOG))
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
            Self::Vodka => vodka::setup(dir, entry, data, log),
        }
    }
}
