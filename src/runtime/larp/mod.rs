//! Everything that is LARP's: its releases, its folder, its `settings.ini`,
//! its environment, its scripts and VISE, which loads into its `bin/`.

pub mod controls;
pub mod env;
pub mod ini;
pub mod vise;

use crate::{
    config::Entry,
    detect, game, host,
    net::{self, Asset},
    runtime::{self, Plan, Vars},
};
use anyhow::{Context as _, Result};
use std::{
    path::{Path, PathBuf},
    process::Child,
    time::SystemTime,
};

pub const REPO: &str = "larpcity/larp";

/// The release file for this PC. On Linux one package serves every card
/// (`run.sh` tells them apart); Windows has one for each maker.
pub fn is_package(name: &str) -> bool {
    if cfg!(windows) {
        name.ends_with(windows_package(host::gpu_names()))
    } else {
        name.ends_with("-linux-FULL.zip")
    }
}

/// How the Windows release file for these graphics adapters ends.
fn windows_package(gpus: &str) -> &'static str {
    if gpus.contains("nvidia") {
        "-windows-FULL.zip"
    } else if gpus.contains("amd") || gpus.contains("radeon") {
        "-windows-amd-FULL.zip"
    } else if gpus.contains(" arc") {
        "-windows-arc-FULL.zip"
    } else {
        "-windows-FULL.zip"
    }
}

/// What tells this platform's package apart.
const SCRIPT: &str = if cfg!(windows) {
    "bin/launch.ps1"
} else {
    "linux/run.sh"
};
/// Where Windows' `launch.ps1` writes the game's log.
pub const GAME_LOG: &str = "logs/play.log";

/// Whether `dir` is a LARP folder.
pub fn is_dir(dir: &Path) -> bool {
    dir.join("bin/larp.exe").is_file() && dir.join(SCRIPT).is_file()
}

/// `dir` or the folder just inside it that is a LARP folder.
pub fn find_dir(dir: &Path) -> Option<PathBuf> {
    runtime::find_in(dir, is_dir)
}

/// The LARP folders under `home`, newest `bin/larp.exe` first.
pub fn detect(home: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(SystemTime, PathBuf)> = Vec::new();
    for (place, depth) in detect::places(home, 1, 2) {
        detect::walk(&place, depth, &mut |dir| {
            let hit = is_dir(dir);
            // Windows' canonical form (\\?\C:\...) is one PowerShell cannot run from
            let real = if cfg!(windows) {
                std::path::absolute(dir)
            } else {
                dir.canonicalize()
            };
            if hit
                && let Ok(path) = real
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
/// `linux.env`, then any `launch*.sh` in each of `dirs` or its `linux/`. On
/// Windows, the folder in `game-dir.txt`.
pub fn game_hints(dirs: &[&Path], linux_env: &Vars, home: &Path) -> Vec<PathBuf> {
    let mut hints: Vec<PathBuf> = Vec::new();
    let mut add = |text: &str| {
        let home = home.to_string_lossy();
        let text = text.replace("${HOME}", &home).replace("$HOME", &home);
        let text = match text.strip_prefix("~/") {
            Some(rest) => format!("{home}/{rest}"),
            None => text,
        };
        if Path::new(&text).has_root() {
            hints.push(text.into());
        }
    };
    if cfg!(windows) {
        for dir in dirs {
            let text = std::fs::read_to_string(dir.join("game-dir.txt")).unwrap_or_default();
            if let Some(line) = text.trim_start_matches('\u{feff}').lines().next() {
                add(line.trim());
            }
        }
    }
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

/// Downloads a release and unpacks it into `root/<tag>`, never over a LARP
/// already there.
pub fn install(asset: &Asset, root: &Path, progress: &mut dyn FnMut(u64)) -> Result<PathBuf> {
    runtime::install_into(asset, root, progress, is_dir, net::unzip)
}

/// The releases that have a package for this PC, newest first.
pub fn releases() -> Result<Vec<Asset>> {
    net::releases(REPO, is_package)
}

/// Windows' package keeps the saves, settings and shader cache inside its own
/// folder, so a new version takes them from the one in use, with LARP's own
/// script. Linux keeps them elsewhere: nothing to do there.
pub fn carry_over(from: &Path, to: &Path, log: &Path) -> Result<()> {
    let script = to.join("bin/update-from-old-folder.ps1");
    let theirs = ["data", "cache", "game-dir.txt"]
        .iter()
        .any(|name| from.join(name).exists());
    // a folder that has saves of its own is left as it is
    let old = from != to && from.join("bin/larp.exe").is_file() && theirs;
    if !cfg!(windows) || !old || !script.is_file() || to.join("data").exists() {
        return Ok(());
    }
    let args = [Path::new("-From"), from, Path::new("-Yes")];
    let status = game::spawn(&script, &args, &[], log, false, None)?.wait()?;
    if !status.success() {
        // there was no data\ before, so this is half of a copy; the script
        // leaves the old one as it is
        let _ = std::fs::remove_dir_all(to.join("data"));
        anyhow::bail!("{}", game::tail(log, 3));
    }
    Ok(())
}

/// What Windows' `launch.ps1` reads at each start: the game's folder, the
/// player's `user.env` with the launch options in it, and a fresh log.
pub(crate) fn prepare_windows(dir: &Path, game_exe: &Path, vars: &Vars) -> Result<()> {
    let folder = game_exe.parent().context("the game has no folder")?;
    env::write_for_powershell(
        &dir.join("game-dir.txt"),
        &format!("{}\n", folder.display()),
    )
    .context("writing game-dir.txt")?;
    env::write_user_env(dir, vars).context("user.env could not be changed; save it as UTF-8")?;
    // or a start that fails early shows, and records, the run before
    game::rotate_create(&dir.join(GAME_LOG)).context("starting a new log")?;
    Ok(())
}

/// A build's own launch scripts, best first. `launch-gta6-larp.sh` knows the
/// game's path and what the build needs set; `linux/run.sh` is LARP's and
/// takes the game's path.
const SCRIPTS: [&str; 2] = ["linux/launch-gta6-larp.sh", "linux/run.sh"];

/// The script that starts the game in `dir`.
pub fn launch_script(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        return dir.join(SCRIPT);
    }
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
    if cfg!(windows) {
        return plan_windows(dir, entry, data);
    }
    let file = env::linux_env(Some(dir));
    let home = data.map_or_else(|| env::data_home(&file, Some(dir)), Path::to_owned);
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

/// Windows' `launch.ps1` takes no game path, and clears every `LARP_*` of its
/// environment: what the game gets goes through `user.env`.
fn plan_windows<'a>(dir: &Path, entry: &Entry, data: Option<&Path>) -> Plan<'a> {
    let mut vars = env::launch_env(&entry.launch, &entry.custom, &Vars::new(), false, None);
    vars.overlay.extend(vars.env);
    if let Some(data) = data {
        let data = data.join("data").display().to_string();
        vars.overlay.insert("LARP_DATA_DIR".to_owned(), data);
    }
    Plan {
        script: launch_script(dir),
        args: Vec::new(),
        env: Vec::new(),
        overlay: vars.overlay,
        gamemode: false,
        // its stderr ends up in logs\play.log
        crash_log: None,
    }
}

/// LARP's first-time setup, `linux/setup.sh`. `data` is set when LARP's data
/// folder is not the usual one.
pub fn setup(dir: &Path, entry: &Entry, data: Option<&Path>, log: &Path) -> Result<Child> {
    let env = environment(entry, &env::linux_env(Some(dir)), false, data).env;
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
    host::any_process(|line| runs(line, b"larp.exe"))
}

/// A Wine process has `…\larp.exe` (or `exe`) as one of its arguments.
pub(crate) fn runs(cmdline: &[u8], exe: &[u8]) -> bool {
    cmdline.split(|&b| b == 0).any(|arg| {
        let name = arg
            .rsplit(|&b| b == b'/' || b == b'\\')
            .next()
            .unwrap_or(arg);
        name.eq_ignore_ascii_case(exe)
    })
}

#[cfg(test)]
mod running_tests {
    use super::runs;

    #[test]
    fn the_game_is_found_by_its_exe_name_under_wine() {
        let wine = b"Z:\\home\\u\\Games\\game\\game_scarlett_master.exe\0-windowed\0";
        assert!(runs(wine, b"game_scarlett_master.exe"));
        assert!(runs(b"/usr/bin/wine\0/g/Game_Scarlett_Master.EXE\0", b"game_scarlett_master.exe"));
        assert!(!runs(b"vim\0game_scarlett_master.exe.txt\0", b"game_scarlett_master.exe"));
    }
}

#[cfg(test)]
mod windows_tests {
    use super::*;

    #[test]
    fn each_maker_of_card_gets_its_own_windows_package() {
        for (gpus, end) in [
            (
                "nvidia geforce rtx 4070\namd radeon(tm) graphics\n",
                "-windows-FULL.zip",
            ),
            ("amd radeon rx 6800\n", "-windows-amd-FULL.zip"),
            ("intel(r) arc(tm) a770 graphics\n", "-windows-arc-FULL.zip"),
            ("", "-windows-FULL.zip"),
        ] {
            assert_eq!(windows_package(gpus), end, "{gpus}");
        }
    }
}

// the fixtures are Linux packages
#[cfg(all(test, unix))]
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
        let larp = |line| runs(line, b"larp.exe");
        assert!(larp(b"Z:\\games\\Larp\\bin\\larp.exe\0run\0"));
        assert!(larp(b"/usr/bin/wine\0/x/larp.exe"));
        assert!(!larp(b"vim\0/x/larp.exe.txt\0"));
        assert!(!larp(b"leek-launcher\0"));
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
