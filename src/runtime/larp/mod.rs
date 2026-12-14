//! Everything that is LARP's: its releases, its folder, its `settings.ini`,
//! its environment, its scripts and VISE, which loads into its `bin/`.

pub mod env;
pub mod ini;
pub mod vise;

use crate::{
    game,
    net::{self, Asset},
    runtime::Vars,
};
use anyhow::{Context as _, Result, bail};
use std::{
    path::{Path, PathBuf},
    process::Child,
};

pub const REPO: &str = "larpcity/larp";

/// The Linux package (NVIDIA and AMD alike; `run.sh` tells them apart). The
/// other packages are Windows builds.
pub fn is_linux_package(name: &str) -> bool {
    name.ends_with("-linux-FULL.zip")
}

/// Whether `dir` is a LARP folder.
pub fn is_dir(dir: &Path) -> bool {
    dir.join("bin/larp.exe").is_file() && dir.join("linux/run.sh").is_file()
}

/// `dir` or the folder just inside it that is a LARP folder.
pub fn find_dir(dir: &Path) -> Option<PathBuf> {
    if is_dir(dir) {
        return Some(dir.to_owned());
    }
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .find(|p| is_dir(p))
}

/// Downloads a release and unpacks it into `root/<tag>`, which must not hold a
/// LARP already: an install is never written over.
pub fn install(asset: &Asset, root: &Path, progress: &mut dyn FnMut(u64)) -> Result<PathBuf> {
    let dest = root.join(&asset.tag);
    if let Some(found) = find_dir(&dest) {
        return Ok(found);
    }
    if dest.exists() {
        bail!(
            "{} exists but holds no LARP; move it away first",
            dest.display()
        );
    }
    std::fs::create_dir_all(root).with_context(|| format!("creating {}", root.display()))?;
    let zip = root.join(format!("{}.part", asset.name));
    let staging = root.join(format!(".{}.unpacking", asset.tag));
    let result = (|| {
        net::download(asset, &zip, progress)?;
        let _ = std::fs::remove_dir_all(&staging);
        net::unzip(&zip, &staging)?;
        if find_dir(&staging).is_none() {
            bail!("{} holds no bin/larp.exe and linux/run.sh", asset.name);
        }
        std::fs::rename(&staging, &dest)?;
        find_dir(&dest).context("the unpacked folder vanished")
    })();
    let _ = std::fs::remove_file(&zip);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// The releases that have a Linux package, newest first.
pub fn releases() -> Result<Vec<Asset>> {
    net::releases(REPO, is_linux_package)
}

/// Starts the game through `linux/run.sh`. `data` is set when LARP's data
/// folder is not the usual one.
pub fn play(
    dir: &Path,
    game_exe: &Path,
    launch: &Vars,
    data: Option<&Path>,
    log: &Path,
) -> Result<Child> {
    let enabled = matches!(
        vise::state(&dir.join("bin")),
        vise::State::Installed { enabled: true, .. }
    );
    let env = environment(launch, enabled, data);
    game::spawn(&dir.join("linux/run.sh"), &[game_exe], &env, log)
}

/// LARP's first-time setup, `linux/setup.sh`.
pub fn setup(dir: &Path, launch: &Vars, data: Option<&Path>, log: &Path) -> Result<Child> {
    let env = environment(launch, false, data);
    game::spawn(&dir.join("linux/setup.sh"), &[], &env, log)
}

fn environment(launch: &Vars, vise: bool, data: Option<&Path>) -> Vec<(String, String)> {
    let overrides = std::env::var("WINEDLLOVERRIDES").ok();
    let mut env = env::launch_env(launch, vise, overrides.as_deref());
    if let Some(data) = data {
        env.push(("LARP_LINUX_DATA".to_owned(), data.display().to_string()));
    }
    env
}

/// Whether any process is running `larp.exe`, started by us or not.
pub fn running() -> bool {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return false;
    };
    processes
        .filter_map(Result::ok)
        .any(|entry| std::fs::read(entry.path().join("cmdline")).is_ok_and(|line| runs_larp(&line)))
}

/// A Wine process has `…\larp.exe` as one of its arguments.
fn runs_larp(cmdline: &[u8]) -> bool {
    cmdline.split(|&b| b == 0).any(|arg| {
        let name = arg
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(arg);
        name.eq_ignore_ascii_case(b"larp.exe")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::pick;

    #[test]
    fn finds_larp_among_command_lines() {
        assert!(runs_larp(b"Z:\\games\\Larp\\bin\\larp.exe\0run\0"));
        assert!(runs_larp(b"/usr/bin/wine\0/x/larp.exe"));
        assert!(!runs_larp(b"vim\0/x/larp.exe.txt\0"));
        assert!(!runs_larp(b"leek-launcher\0"));
    }

    /// Downloads the real latest release (about 135 MB) into `scratch/`.
    /// `cargo test -- --ignored`
    #[test]
    #[ignore = "network, large download"]
    fn the_latest_release_installs() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/live-larp");
        let releases = releases().unwrap();
        let latest = pick(&releases, false).unwrap();
        let pre = pick(&releases, true).unwrap();
        println!(
            "latest {} ({}), pre-release {} ({})",
            latest.tag, latest.name, pre.tag, pre.name
        );
        let mut done = 0;
        let dir = install(latest, &root, &mut |d| done = d).unwrap();
        assert!(is_dir(&dir));
        println!(
            "installed to {} after {done} of {} bytes",
            dir.display(),
            latest.size
        );
    }
}
