//! Everything that is Vodka's. Vodka is a fork of LARP: it reads the same
//! `settings.ini` and `LARP_*` variables, and has its own package and scripts.
//!
//! What it keeps (saves, settings, Proton prefix, caches) goes in a folder of
//! the launcher's own, so a Vodka the player set up by hand is never written to.

use crate::{
    config::{Entry, home, xdg},
    game, host,
    net::{self, Asset},
    runtime::{self, Plan, Vars, larp, larp::env},
};
use anyhow::{Context as _, Result, bail};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command},
};

pub const REPO: &str = "skuza-oss/vodka";
/// Vodka's end, for the Play and Install pages.
pub const DISCONTINUED: &str = "Vodka Has Been Discontinued";
pub const DISCONTINUED_WHY: &str = "Its developer, SKUZA, announced on December 24, 2026 that they are no longer developing, maintaining or distributing it. GitHub had blocked its repository two days earlier, after a copyright (DMCA) notice from Take-Two. Its website and its GTA HUB page are gone too.";
pub const DISCONTINUED_HERE: &str = "Leek Launcher still supports Vodka, and nothing was removed. If you already have it, choose its folder on the Install page and play as before. The launcher cannot download it any more. Be careful with new download pages that use the Vodka name: they are not from SKUZA.";
const PACKAGE: &str = "vodka-linux-x86_64.tar.gz";

/// Launch options that Vodka does not read.
pub const UNUSED: [&str; 3] = [
    "LARP_PIPELINE_BLOBS",
    "LARP_LINUX_GPU",
    "LARP_LINUX_INHIBIT_IDLE",
];

pub fn is_dir(dir: &Path) -> bool {
    dir.join("vodka.exe").is_file() && dir.join("linux/run.sh").is_file()
}

/// The version a Vodka folder holds: the newest heading of its CHANGELOG.md,
/// such as "0.7.3" from "## 0.7.3 - Zero-rebuild fix".
pub fn version(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("CHANGELOG.md")).ok()?;
    text.lines()
        .find_map(|line| line.strip_prefix("## "))
        .and_then(|heading| heading.split_whitespace().next())
        .map(|word| word.trim_start_matches('v').to_owned())
        .filter(|word| word.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

/// The numbers of a version such as "v0.7.10", for comparing.
fn numbers(version: &str) -> Vec<u32> {
    version
        .trim_start_matches('v')
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// Whether `have` is `release` or newer.
pub fn at_least(have: &str, release: &str) -> bool {
    numbers(have) >= numbers(release)
}

pub fn releases() -> Result<Vec<Asset>> {
    net::releases(REPO, |name| name == PACKAGE)
}

pub fn install(asset: &Asset, root: &Path, progress: &mut dyn FnMut(u64)) -> Result<PathBuf> {
    runtime::install_into(asset, root, progress, is_dir, |archive, to| {
        std::fs::create_dir_all(to)?;
        let status = Command::new("tar")
            .arg("-xzf")
            .arg(archive)
            .arg("-C")
            .arg(to)
            .status()
            .context("running tar")?;
        if !status.success() {
            bail!("tar could not unpack {}", archive.display());
        }
        Ok(())
    })
}

/// Where the launcher keeps Vodka's own files; `data/<title>/settings.ini` is under it.
pub fn data_home() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("leek-launcher/vodka-data")
}

/// The variables to start Vodka's scripts with, its files kept under `own`.
/// Vodka's package has no DLSS or FSR files: they are only read from the first
/// of `larp_dirs` that has them.
fn environment(
    dir: &Path,
    entry: &Entry,
    own: &Path,
    larp_dirs: &[PathBuf],
) -> Vec<(String, String)> {
    let mut vars: Vec<(String, String)> = [
        ("LARP_LINUX_DATA", "data"),
        ("LARP_LINUX_CACHE", "cache"),
        ("WINEPREFIX", "proton"),
    ]
    .map(|(name, folder)| (name.to_owned(), own.join(folder).display().to_string()))
    .into();
    // Vodka's run.sh leaves NVIDIA's driver cache shared, size-capped and pruned;
    // give it its own, as LARP's run.sh does (the player's variables still win)
    let gl_cache = own.join("cache/gl-shader-cache").display().to_string();
    for (name, value) in [
        ("__GL_SHADER_DISK_CACHE", "1"),
        ("__GL_SHADER_DISK_CACHE_SKIP_CLEANUP", "1"),
        ("__GL_SHADER_DISK_CACHE_PATH", gl_cache.as_str()),
    ] {
        vars.push((name.to_owned(), value.to_owned()));
    }
    for (name, folder) in [("LARP_DLSS_PATH", "dlss"), ("LARP_FSR_PATH", "fsr")] {
        if !dir.join(folder).is_dir()
            && let Some(theirs) = larp_dirs
                .iter()
                .map(|d| d.join(folder))
                .find(|d| has_dll(d))
        {
            vars.push((name.to_owned(), theirs.display().to_string()));
        }
    }
    let mut launch = entry.launch.clone();
    launch.retain(|name, _| !UNUSED.contains(&name.as_str()));
    // the player's own variables come last, so they win
    let mut chosen = env::launch_env(&launch, &entry.custom, &Vars::new(), false, None).env;
    // The Video page's choices come from Vodka's own settings.ini, which has
    // some that LARP lacks (XeSS, 20 fps): LARP's list would drop them
    for name in ["LARP_UPSCALER", "LARP_FRAME_GENERATOR", "LARP_FRAME_RATE"] {
        if let Some(value) = launch.get(name)
            && !chosen.iter().any(|(n, _)| n == name)
        {
            chosen.push((name.to_owned(), value.clone()));
        }
    }
    // Vodka takes the upscaler mode as a number only; LARP takes the words too
    for (name, value) in &mut chosen {
        if name == "LARP_UPSCALER_SCALE"
            && let Some(number) = scale(value)
        {
            *value = number.to_string();
        }
    }
    vars.extend(chosen);
    vars
}

/// The render size per side that an upscaler mode stands for, as in Vodka's
/// own `settings.rs`.
fn scale(mode: &str) -> Option<f64> {
    Some(match mode {
        "native" => 1.0,
        "ultra quality" => 0.77,
        "quality" => 2.0 / 3.0,
        "balanced" => 0.58,
        "performance" => 0.5,
        "ultra performance" => 1.0 / 3.0,
        _ => return None,
    })
}

fn has_dll(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|files| {
        files
            .flatten()
            .any(|f| f.path().extension().is_some_and(|e| e == "dll"))
    })
}

/// Where LARP keeps DLSS and FSR files: its data folder, then each build's `bin`.
fn larp_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![env::data_home(&env::linux_env(None), None)];
    dirs.extend(larp::detect(&home()).into_iter().map(|d| d.join("bin")));
    dirs
}

pub fn plan<'a>(dir: &Path, game_exe: &'a Path, entry: &Entry, data: Option<&Path>) -> Plan<'a> {
    let own = data.map_or_else(data_home, Path::to_owned);
    let mut args = vec![game_exe];
    // Vodka takes the console only as an argument; with none it runs as Series X
    let console = match entry.custom.get("VODKA_CONSOLE").map(String::as_str) {
        Some("series-s") => Some("series-s"),
        Some("series-x") => Some("series-x"),
        _ => None,
    };
    if console.is_some() || entry.skip_intro {
        args.push(Path::new("--"));
    }
    if let Some(console) = console {
        args.extend(["--console", console].map(Path::new));
    }
    if entry.skip_intro {
        args.extend(["--", "-skipToIIS"].map(Path::new));
    }
    Plan {
        script: dir.join("linux/run.sh"),
        args,
        env: environment(dir, entry, &own, &larp_dirs()),
        overlay: Vars::new(),
        gamemode: !entry.no_gamemode && game::on_path("gamemoderun"),
        // Vodka logs to stderr: it stays in play.log, where Run History reads it
        crash_log: None,
    }
}

/// Microsoft's shader compiler, which the package may not ship.
pub fn has_compiler(dir: &Path) -> bool {
    dir.join("d3dcompiler_47.dll").is_file()
}

/// Puts the compiler beside `vodka.exe`; Proton makes the prefix on first start.
pub fn setup(dir: &Path, entry: &Entry, data: Option<&Path>, log: &Path) -> Result<Child> {
    let own = data.map_or_else(data_home, Path::to_owned);
    let env = environment(dir, entry, &own, &larp_dirs());
    let script = dir.join("linux/setup.sh");
    game::spawn(
        &script,
        &[Path::new("--install-compiler")],
        &env,
        log,
        false,
        None,
    )
}

pub fn running() -> bool {
    host::any_process(|line| larp::runs(line, b"vodka.exe"))
}

// the paths expected here are Linux ones
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn intro_skip_is_a_title_argument_after_runtime_options() {
        let dir = Path::new("/vodka");
        let game = Path::new("/game.exe");
        let mut entry = Entry::default();
        assert_eq!(plan(dir, game, &entry, None).args, [game]);

        entry.skip_intro = true;
        assert_eq!(
            plan(dir, game, &entry, None).args,
            ["/game.exe", "--", "--", "-skipToIIS"].map(Path::new)
        );

        entry
            .custom
            .insert("VODKA_CONSOLE".into(), "series-s".into());
        assert_eq!(
            plan(dir, game, &entry, None).args,
            [
                "/game.exe",
                "--",
                "--console",
                "series-s",
                "--",
                "-skipToIIS"
            ]
            .map(Path::new)
        );
    }

    #[test]
    fn everything_vodka_writes_is_in_the_launchers_folder() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-vodka");
        let larp = dir.join("larp-home");
        std::fs::create_dir_all(larp.join("dlss")).unwrap();
        std::fs::write(larp.join("dlss/nvngx_dlss.dll"), "").unwrap();
        // an empty folder is passed over
        std::fs::create_dir_all(larp.join("fsr")).unwrap();
        let mut entry = Entry::default();
        entry.launch.insert("LARP_REFLEX".into(), "on".into());
        entry.launch.insert("LARP_LINUX_GPU".into(), "amd".into());
        let env: Vars = environment(&dir, &entry, Path::new("/own"), std::slice::from_ref(&larp))
            .into_iter()
            .collect();
        assert_eq!(env["LARP_LINUX_DATA"], "/own/data");
        assert_eq!(env["LARP_LINUX_CACHE"], "/own/cache");
        assert_eq!(env["WINEPREFIX"], "/own/proton");
        assert_eq!(
            env["__GL_SHADER_DISK_CACHE_PATH"],
            "/own/cache/gl-shader-cache"
        );
        assert_eq!(
            env["LARP_DLSS_PATH"],
            larp.join("dlss").display().to_string()
        );
        assert!(!env.contains_key("LARP_FSR_PATH"));
        assert_eq!(env["LARP_REFLEX"], "on");
        assert!(!env.contains_key("LARP_LINUX_GPU"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn choices_reach_vodka_in_the_form_it_reads() {
        let mut entry = Entry::default();
        entry.launch.insert("LARP_UPSCALER".into(), "xess".into());
        entry.launch.insert("LARP_FRAME_RATE".into(), "20".into());
        entry
            .launch
            .insert("LARP_UPSCALER_SCALE".into(), "performance".into());
        let env: Vars = environment(Path::new("/none"), &entry, Path::new("/own"), &[])
            .into_iter()
            .collect();
        assert_eq!(env["LARP_UPSCALER"], "xess");
        assert_eq!(env["LARP_FRAME_RATE"], "20");
        assert_eq!(env["LARP_UPSCALER_SCALE"], "0.5");
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(at_least("0.7.7", "v0.7.7"));
        assert!(at_least("0.7.10", "v0.7.7"));
        assert!(!at_least("0.7.3", "v0.7.7"));
    }

    #[test]
    fn reads_the_newest_changelog_heading() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("CHANGELOG.md"), "# Changelog\n\n## 0.7.3 - Fix\n\n## 0.7.2 - Old\n").unwrap();
        assert_eq!(version(dir.path()).as_deref(), Some("0.7.3"));
    }
}
