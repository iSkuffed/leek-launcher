//! The launcher's own settings, `config.toml`, and where folders are.

use crate::runtime::{Runtime, Vars};
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub runtime: Runtime,
    /// The game is the same whatever runs it.
    pub game_exe: Option<PathBuf>,
    pub update_check_off: bool,
    /// On when the release provides a music source, unless muted with the speaker in the title bar.
    pub launcher_music: Option<bool>,
    pub launcher_music_volume: Option<u8>,
    /// The picture above the Play button.
    pub play_logo: PlayLogo,
    /// Anonymous run reports: `None` until the player has answered, and then
    /// what they answered. Nothing is sent unless it is `Some(true)`.
    pub share_reports: Option<bool>,
    /// Last, as TOML writes tables after plain keys.
    pub runtimes: BTreeMap<Runtime, Entry>,
}

/// Which logo the Play page shows.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlayLogo {
    #[default]
    GrandTheftAutoVi,
    ClaudeTheftAuto,
}

impl PlayLogo {
    pub const DEFAULT: Self = Self::GrandTheftAutoVi;

    pub fn name(self) -> &'static str {
        match self {
            Self::GrandTheftAutoVi => "Grand Theft Auto VI",
            Self::ClaudeTheftAuto => "Claude Theft Auto",
        }
    }

    /// The other one.
    pub fn other(self) -> Self {
        match self {
            Self::GrandTheftAutoVi => Self::ClaudeTheftAuto,
            Self::ClaudeTheftAuto => Self::GrandTheftAutoVi,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// The runtime's folder.
    pub dir: Option<PathBuf>,
    /// Where releases are unpacked; the default when unset.
    pub install_dir: Option<PathBuf>,
    pub prerelease: bool,
    /// Launch options by environment variable name.
    pub launch: Vars,
    /// Any other environment variables for the game: the player's own.
    pub custom: Vars,
    /// Pass the title's intro skip argument when running with Vodka.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub skip_intro: bool,
    /// Both are on unless switched off here.
    pub no_gamemode: bool,
    pub no_crash_log: bool,
}

static EMPTY: Entry = Entry {
    dir: None,
    install_dir: None,
    prerelease: false,
    launch: BTreeMap::new(),
    custom: BTreeMap::new(),
    skip_intro: false,
    no_gamemode: false,
    no_crash_log: false,
};

impl Config {
    /// The chosen runtime's entry.
    pub fn entry(&self) -> &Entry {
        self.runtimes.get(&self.runtime).unwrap_or(&EMPTY)
    }

    pub fn entry_mut(&mut self) -> &mut Entry {
        self.runtimes.entry(self.runtime).or_default()
    }

    /// Fills in the runtime folder and the game where they are unset or gone,
    /// from `builds` (this runtime's, newest first) and what is on disk. What
    /// is set and still there is left alone. Returns what it set.
    pub fn adopt(&mut self, builds: &[PathBuf], home: &Path, linux_env: &Vars) -> Adopted {
        let runtime = self.runtime;
        let mut adopted = Adopted::default();
        let kept = self.entry().dir.clone().filter(|d| runtime.is_dir(d));
        if kept.is_none()
            && let Some(dir) = builds.first()
        {
            self.entry_mut().dir = Some(dir.clone());
            adopted.runtime_dir = Some(dir.clone());
        }
        if self.game_exe.as_ref().is_none_or(|p| !p.is_file()) {
            // the chosen build's own scripts first, then the other builds'
            let dirs: Vec<&Path> = (self.entry().dir.iter().chain(builds))
                .map(PathBuf::as_path)
                .collect();
            let hints = runtime.game_hints(&dirs, linux_env, home);
            if let Some(exe) = crate::game::find_exe(home, &hints) {
                self.game_exe = Some(exe.clone());
                adopted.game_exe = Some(exe);
            }
        }
        adopted
    }
}

/// What `Config::adopt` set.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Adopted {
    pub runtime_dir: Option<PathBuf>,
    pub game_exe: Option<PathBuf>,
}

const FILE: &str = "config.toml";

pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var).map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// An XDG folder; on Windows the settings go in `%APPDATA%` and everything
/// else in `%LOCALAPPDATA%`.
pub fn xdg(var: &str, fallback: &str) -> PathBuf {
    let var = match var {
        "XDG_CONFIG_HOME" if cfg!(windows) => "APPDATA",
        _ if cfg!(windows) => "LOCALAPPDATA",
        var => var,
    };
    match std::env::var_os(var) {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => home().join(fallback),
    }
}

/// The config in `dir`. A file that cannot be read is moved aside, not
/// overwritten by the next save.
pub fn load(dir: &Path) -> (Config, Option<String>) {
    let path = dir.join(FILE);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (Config::default(), None);
    };
    match toml::from_str::<Config>(&text) {
        Ok(mut config) => {
            // a file brought over from Linux may name a runtime Windows lacks
            if !Runtime::ALL.contains(&config.runtime) {
                config.runtime = Runtime::default();
            }
            (config, None)
        }
        Err(error) => {
            let aside = dir.join("config.toml.bad");
            let _ = std::fs::rename(&path, &aside);
            let message = format!(
                "config.toml was broken, moved to {}: {error}",
                aside.display()
            );
            (Config::default(), Some(message))
        }
    }
}

pub fn save(dir: &Path, config: &Config) -> Result<()> {
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let temp = dir.join("config.toml.new");
    std::fs::write(&temp, toml::to_string_pretty(config)?)?;
    std::fs::rename(&temp, dir.join(FILE))?;
    Ok(())
}

// the fixtures are Linux ones, and Windows has LARP only
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn each_runtime_keeps_its_own_entry() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-config");
        let mut config = Config::default();
        config.entry_mut().dir = Some("/larp".into());
        config
            .entry_mut()
            .launch
            .insert("LARP_REFLEX".into(), "on".into());
        config.runtime = Runtime::Vodka;
        config.entry_mut().dir = Some("/vodka".into());
        save(&dir, &config).unwrap();
        let (read, problem) = load(&dir);
        assert_eq!(problem, None);
        assert_eq!(read.runtime, Runtime::Vodka);
        assert_eq!(read.entry().dir.as_deref(), Some(Path::new("/vodka")));
        assert!(read.entry().launch.is_empty());
        let larp = &read.runtimes[&Runtime::Larp];
        assert_eq!(larp.dir.as_deref(), Some(Path::new("/larp")));
        assert_eq!(larp.launch["LARP_REFLEX"], "on");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_play_logo_is_the_official_one_unless_chosen_and_old_configs_load() {
        let old: Config = toml::from_str("update_check_off = true\n").unwrap();
        assert_eq!(old.play_logo, PlayLogo::GrandTheftAutoVi);
        let mut config = Config::default();
        config.play_logo = PlayLogo::ClaudeTheftAuto;
        let text = toml::to_string_pretty(&config).unwrap();
        assert!(text.contains("play_logo = \"claude-theft-auto\""), "{text}");
        let read: Config = toml::from_str(&text).unwrap();
        assert_eq!(read.play_logo, PlayLogo::ClaudeTheftAuto);
        assert_eq!(read.play_logo.other().other(), read.play_logo);
    }

    fn fake_larp(dir: &Path) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("linux")).unwrap();
        std::fs::write(dir.join("bin/larp.exe"), "").unwrap();
        std::fs::write(dir.join("linux/run.sh"), "").unwrap();
    }

    #[test]
    fn adopting_fills_gaps_and_keeps_what_is_set_and_there() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-adopt");
        let _ = std::fs::remove_dir_all(&home);
        let (a, b) = (home.join("Downloads/a"), home.join("Downloads/b"));
        fake_larp(&a);
        fake_larp(&b);
        let exe = home.join("Games/GTA/game").join(crate::game::EXE);
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, "").unwrap();
        // the player's own files, which detection must not touch
        let settings = home.join(".local/share/larp/data/X/settings.ini");
        let env = home.join(".config/larp/linux.env");
        for (file, text) in [
            (&settings, "[a]\nx = default\n"),
            (&env, "LARP_REFLEX=on\n"),
        ] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
        }
        let before = [&settings, &env].map(|f| {
            (
                std::fs::read(f).unwrap(),
                f.metadata().unwrap().modified().unwrap(),
            )
        });

        let builds = vec![a.clone(), b.clone()];
        let mut config = Config::default();
        let adopted = config.adopt(&builds, &home, &Vars::new());
        assert_eq!(adopted.runtime_dir.as_deref(), Some(a.as_path()));
        assert_eq!(adopted.game_exe.as_deref(), Some(exe.as_path()));
        assert_eq!(config.entry().dir.as_deref(), Some(a.as_path()));

        // set and still there: nothing is replaced
        config.entry_mut().dir = Some(b.clone());
        assert_eq!(
            config.adopt(&builds, &home, &Vars::new()),
            Adopted::default()
        );
        assert_eq!(config.entry().dir.as_deref(), Some(b.as_path()));

        // gone: replaced
        std::fs::remove_dir_all(&b).unwrap();
        config.game_exe = Some(home.join("moved.exe"));
        let adopted = config.adopt(&builds[..1], &home, &Vars::new());
        assert_eq!(adopted.runtime_dir.as_deref(), Some(a.as_path()));
        assert_eq!(adopted.game_exe.as_deref(), Some(exe.as_path()));

        // nothing to find: nothing set
        let mut empty = Config::default();
        assert_eq!(
            empty.adopt(&[], &home.join("void"), &Vars::new()),
            Adopted::default()
        );

        let after = [&settings, &env].map(|f| {
            (
                std::fs::read(f).unwrap(),
                f.metadata().unwrap().modified().unwrap(),
            )
        });
        assert_eq!(before, after);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
