//! Everything that is LARP's: its releases, its folder, its `settings.ini`,
//! its environment, its scripts and VISE, which loads into its `bin/`.

pub mod controls;
pub mod env;
pub mod ini;
pub mod vise;

use crate::{
    config::Entry,
    detect, game,
    net::{self, Asset},
    runtime::{Plan, Vars},
};
use anyhow::{Context as _, Result, bail};
use std::{
    path::{Path, PathBuf},
    process::Child,
    time::SystemTime,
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

/// The LARP folders under `home`, newest `bin/larp.exe` first.
pub fn detect(home: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for (place, depth) in detect::places(home, 1, 2) {
        detect::walk(&place, depth, &mut |dir| {
            let hit = is_dir(dir);
            if hit
                && let Ok(path) = dir.canonicalize()
                && let Ok(built) = path
                    .join("bin/larp.exe")
                    .metadata()
                    .and_then(|m| m.modified())
            {
                found.push((built, path));
            }
            hit
        });
    }
    found.sort_by(|a, b| b.cmp(a));
    found.dedup_by(|a, b| a.1 == b.1);
    found.into_iter().map(|(_, path)| path).collect()
}

/// Paths of the game that LARP's own files name: `LARP_GAME_EXE` in
/// `linux.env`, then any `launch*.sh` in each of `dirs` or its `linux/`.
pub fn game_hints(dirs: &[&Path], linux_env: &Vars, home: &Path) -> Vec<PathBuf> {
    let mut hints: Vec<PathBuf> = Vec::new();
    let mut add = |text: &str| {
        let home = home.to_string_lossy();
        let text = text.replace("${HOME}", &home).replace("$HOME", &home);
        let text = match text.strip_prefix("~/") {
            Some(rest) => format!("{home}/{rest}"),
            None => text,
        };
        if text.starts_with('/') {
            hints.push(text.into());
        }
    };
    if let Some(value) = linux_env.get("LARP_GAME_EXE") {
        add(value);
    }
    for folder in dirs.iter().flat_map(|d| [d.to_path_buf(), d.join("linux")]) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        let mut scripts: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                name.starts_with("launch") && name.ends_with(".sh")
            })
            .collect();
        scripts.sort();
        for script in scripts {
            let text = std::fs::read_to_string(script).unwrap_or_default();
            for token in text.split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '=')) {
                if token.ends_with(game::EXE) {
                    add(token);
                }
            }
        }
    }
    hints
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

/// A build's own launch scripts, best first. `launch-gta6-larp.sh` knows the
/// game's path and what the build needs set; `linux/run.sh` is LARP's and
/// takes the game's path.
const SCRIPTS: [&str; 2] = ["linux/launch-gta6-larp.sh", "linux/run.sh"];

/// The script that starts the game in `dir`.
pub fn launch_script(dir: &Path) -> PathBuf {
    SCRIPTS
        .iter()
        .map(|script| dir.join(script))
        .find(|script| script.is_file())
        .unwrap_or_else(|| dir.join("linux/run.sh"))
}

/// Where a build's stderr is kept: `stderr-<folder name>.log` in LARP's data folder.
pub fn crash_log(dir: &Path, data_home: &Path) -> PathBuf {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    data_home.join(format!("stderr-{name}.log"))
}

/// What `play` starts: `bash script args`, with `env` added to the launcher's.
pub fn plan<'a>(
    dir: &Path,
    game_exe: &'a Path,
    entry: &Entry,
    data: Option<&Path>,
) -> Plan<'a> {
    let file = env::linux_env();
    let home = data.map_or_else(|| env::data_home(&file), Path::to_owned);
    plan_with(dir, game_exe, entry, data, &file, &home, game::on_path("gamemoderun"))
}

fn plan_with<'a>(
    dir: &Path,
    game_exe: &'a Path,
    entry: &Entry,
    data: Option<&Path>,
    linux_env: &Vars,
    data_home: &Path,
    gamemode_installed: bool,
) -> Plan<'a> {
    let script = launch_script(dir);
    // a build's own script sets VISE's override itself, as it sets the rest
    let direct = script.ends_with("linux/run.sh");
    let vise = direct
        && matches!(
            vise::state(&dir.join("bin")),
            vise::State::Installed { enabled: true, .. }
        );
    let added = environment(entry, linux_env, vise, data);
    Plan {
        args: if direct { vec![game_exe] } else { Vec::new() },
        env: added.env,
        overlay: added.overlay,
        gamemode: gamemode_installed && !entry.no_gamemode,
        crash_log: (!entry.no_crash_log).then(|| crash_log(dir, data_home)),
        script,
    }
}

/// LARP's first-time setup, `linux/setup.sh`. `data` is set when LARP's data
/// folder is not the usual one.
pub fn setup(dir: &Path, entry: &Entry, data: Option<&Path>, log: &Path) -> Result<Child> {
    let env = environment(entry, &env::linux_env(), false, data).env;
    game::spawn(&dir.join("linux/setup.sh"), &[], &env, log, false, None)
}

fn environment(entry: &Entry, linux_env: &Vars, vise: bool, data: Option<&Path>) -> env::Added {
    let overrides = std::env::var("WINEDLLOVERRIDES").ok();
    let mut added = env::launch_env(&entry.launch, &entry.custom, linux_env, vise, overrides.as_deref());
    if let Some(data) = data {
        added.env.push(("LARP_LINUX_DATA".to_owned(), data.display().to_string()));
    }
    added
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
    use std::time::Duration;

    /// A fake LARP folder built `age` seconds ago.
    fn fake_larp(dir: &Path, age: u64) {
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("linux")).unwrap();
        std::fs::write(dir.join("linux/run.sh"), "").unwrap();
        let exe = std::fs::File::create(dir.join("bin/larp.exe")).unwrap();
        exe.set_modified(SystemTime::now() - Duration::from_secs(age))
            .unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scratch")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn builds_are_found_nearby_and_the_newest_comes_first() {
        let home = scratch("test-detect-builds");
        fake_larp(&home.join("Downloads/old"), 5000);
        fake_larp(&home.join("Downloads/new"), 10);
        fake_larp(&home.join("Games/larp-pack/inner"), 100);
        fake_larp(&home.join("larp-at-home"), 200);
        // too deep, and not a LARP (no linux/run.sh)
        fake_larp(&home.join("Downloads/a/b/c/deep"), 1);
        fake_larp(&home.join("Downloads/half"), 1);
        std::fs::remove_file(home.join("Downloads/half/linux/run.sh")).unwrap();
        let names: Vec<_> = detect(&home)
            .iter()
            .map(|p| p.strip_prefix(&home).unwrap().to_owned())
            .collect();
        let want = [
            "Downloads/new",
            "Games/larp-pack/inner",
            "larp-at-home",
            "Downloads/old",
        ];
        assert_eq!(names, want.map(PathBuf::from));
        assert!(detect(&home.join("nothing-here")).is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_game_path_larp_already_knows_is_read_from_its_files() {
        let home = scratch("test-detect-hints");
        let build = home.join("Downloads/build");
        fake_larp(&build, 1);
        std::fs::write(
            build.join("linux/launch-x.sh"),
            "#!/bin/bash\nexec run.sh \\\n  \"$HOME/Games/GTA/game/game_scarlett_master.exe\" \\\n  --x\n",
        )
        .unwrap();
        let file: Vars = [(
            "LARP_GAME_EXE".to_owned(),
            "/other/game_scarlett_master.exe".to_owned(),
        )]
        .into();
        assert_eq!(
            game_hints(&[&build], &file, &home),
            [
                PathBuf::from("/other/game_scarlett_master.exe"),
                home.join("Games/GTA/game/game_scarlett_master.exe")
            ]
        );
        assert!(game_hints(&[], &Vars::new(), &home).is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_builds_own_launch_script_is_preferred() {
        let dir = scratch("test-launch-script");
        fake_larp(&dir, 1);
        let run = dir.join("linux/run.sh");
        let game = Path::new("/g/game.exe");
        let entry = Entry::default();
        let plan = |entry: &Entry, gamemode| {
            plan_with(&dir, game, entry, None, &Vars::new(), Path::new("/data"), gamemode)
        };
        // only run.sh: it gets the game's path
        assert_eq!(launch_script(&dir), run);
        assert_eq!(plan(&entry, false).args, [game]);
        let gta = dir.join("linux/launch-gta6-larp.sh");
        std::fs::write(&gta, "").unwrap();
        assert_eq!(launch_script(&dir), gta);
        // the build's script knows the game itself
        assert!(plan(&entry, false).args.is_empty());
        // nothing at all: the old answer, run.sh
        assert_eq!(launch_script(&dir.join("nowhere")), dir.join("nowhere/linux/run.sh"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn gamemode_and_the_crash_log_follow_their_switches() {
        let dir = scratch("test-wrappers");
        fake_larp(&dir, 1);
        let game = Path::new("/g/game.exe");
        let mut entry = Entry::default();
        let plan = |entry: &Entry, gamemode| {
            plan_with(&dir, game, entry, None, &Vars::new(), Path::new("/data"), gamemode)
        };
        let log = Path::new("/data/stderr-test-wrappers.log");
        let on = plan(&entry, true);
        assert!(on.gamemode);
        assert_eq!(on.crash_log.as_deref(), Some(log));
        // not installed: no wrapper, whatever the switch
        assert!(!plan(&entry, false).gamemode);
        entry.no_gamemode = true;
        entry.no_crash_log = true;
        let off = plan(&entry, true);
        assert!(!off.gamemode && off.crash_log.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
