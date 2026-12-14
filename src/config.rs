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
    /// Last, as TOML writes tables after plain keys.
    pub runtimes: BTreeMap<Runtime, Entry>,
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
}

static EMPTY: Entry = Entry {
    dir: None,
    install_dir: None,
    prerelease: false,
    launch: BTreeMap::new(),
};

impl Config {
    /// The chosen runtime's entry.
    pub fn entry(&self) -> &Entry {
        self.runtimes.get(&self.runtime).unwrap_or(&EMPTY)
    }

    pub fn entry_mut(&mut self) -> &mut Entry {
        self.runtimes.entry(self.runtime).or_default()
    }
}

const FILE: &str = "config.toml";

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

pub fn xdg(var: &str, fallback: &str) -> PathBuf {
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
            if !config.runtime.available() {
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

#[cfg(test)]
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
        // Vodka is not there yet, so LARP is picked
        assert_eq!(read.runtime, Runtime::Larp);
        assert_eq!(read.entry().dir.as_deref(), Some(Path::new("/larp")));
        assert_eq!(read.entry().launch["LARP_REFLEX"], "on");
        assert_eq!(
            read.runtimes[&Runtime::Vodka].dir.as_deref(),
            Some(Path::new("/vodka"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
