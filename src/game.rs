//! Running a runtime's script and reading what it logged.

use crate::{detect, host};
use anyhow::{Context as _, Result};
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    process::{Child, Stdio},
};

pub const EXE: &str = "game_scarlett_master.exe";

/// Steam's own library folders, under the home folder.
const STEAM: [&str; 3] = [
    ".steam/steam/steamapps/common",
    ".local/share/Steam/steamapps/common",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common",
];

/// The executable `path` names: the file, or the folder that holds it (as
/// LARP's `run.sh` also takes it).
fn exe_at(path: &Path) -> Option<PathBuf> {
    [path.to_owned(), path.join(EXE), path.join("game").join(EXE)]
        .into_iter()
        .find(|p| p.is_file() && p.file_name().is_some_and(|n| n == EXE))
}

/// The player's copy of the game. A path a runtime already knows (`hints`)
/// wins; else the first in the usual places, shortest path first.
pub fn find_exe(home: &Path, hints: &[PathBuf]) -> Option<PathBuf> {
    if let Some(exe) = hints.iter().find_map(|h| exe_at(h)) {
        return Some(exe);
    }
    let mut places = detect::places(home, 2, 3);
    if cfg!(not(windows)) {
        places.extend(STEAM.iter().map(|s| (home.join(s), 2)));
    }
    let mut found = Vec::new();
    for (place, depth) in places {
        detect::walk(&place, depth, &mut |dir| {
            let exe = dir.join(EXE);
            let hit = exe.is_file();
            if hit {
                found.push(exe);
            }
            hit
        });
    }
    found.sort_by_key(|p| (p.as_os_str().len(), p.clone()));
    found.into_iter().next()
}

/// Only ever asked about GameMode, a Linux program.
#[cfg(windows)]
pub fn on_path(_name: &str) -> bool {
    false
}

/// Whether `name` is an executable file in a `PATH` folder.
#[cfg(unix)]
pub fn on_path(name: &str) -> bool {
    if host::in_flatpak() {
        return host::host_has(name);
    }
    use std::os::unix::fs::PermissionsExt as _;
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            dir.join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
    })
}

/// Starts a fresh `path`, keeping the one before as `path.1`.
pub fn rotate_create(path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    if path.exists() {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        std::fs::rename(path, old)?;
    }
    std::fs::File::create(path)
}

/// The program that runs a runtime's script.
pub const SHELL: &str = if cfg!(windows) { "powershell" } else { "bash" };

/// Starts a script with its output going to `log`, and its stderr to
/// `stderr` instead when given (rotated, see `rotate_create`). `gamemode`
/// runs it under `gamemoderun`. It gets its own process group, so closing or
/// interrupting the launcher leaves the game be. On Windows the script is
/// PowerShell, and no console window shows.
pub fn spawn(
    script: &Path,
    args: &[&Path],
    env: &[(String, String)],
    log: &Path,
    gamemode: bool,
    stderr: Option<&Path>,
) -> Result<Child> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    let err = match stderr {
        Some(path) => {
            rotate_create(path).with_context(|| format!("creating {}", path.display()))?
        }
        None => out.try_clone()?,
    };
    let mut command = if gamemode {
        let mut command = host::command("gamemoderun", env);
        command.arg(SHELL);
        command
    } else {
        host::command(SHELL, env)
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
        command.creation_flags(0x0800_0000 | 0x0000_0200);
        command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
    }
    command
        .arg(script)
        .args(args)
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .with_context(|| format!("starting {}", script.display()))
}

/// `text` without the terminal color codes LARP writes into its log.
pub(crate) fn without_colors(text: &str) -> String {
    let mut parts = text.split('\x1b');
    let mut out = parts.next().unwrap_or("").to_owned();
    for part in parts {
        // "[32m" and the like: drop up to and with the closing letter
        out.push_str(
            part.split_once(|c: char| c.is_ascii_alphabetic())
                .map_or("", |(_, rest)| rest),
        );
    }
    out
}

/// The last `lines` lines of a log.
pub fn tail(path: &Path, lines: usize) -> String {
    let read = || -> std::io::Result<String> {
        let mut file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(16 * 1024)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    };
    let text = without_colors(&read().unwrap_or_default());
    let mut last: Vec<&str> = text.lines().rev().take(lines).collect();
    last.reverse();
    last.join("\n")
}

// the scripts in these are bash
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn exe(home: &Path, rel: &str) -> PathBuf {
        let dir = home.join(rel);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(EXE), "").unwrap();
        dir.join(EXE)
    }

    #[test]
    fn the_game_is_found_in_the_usual_places_and_a_known_path_wins() {
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-find-exe");
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(find_exe(&home, &[]), None);
        let steam = exe(&home, ".local/share/Steam/steamapps/common/GTA VI");
        assert_eq!(find_exe(&home, &[]), Some(steam));
        let games = exe(&home, "Games/GTA/game");
        let backup = exe(&home, "Games/GTA backup/game");
        // the shorter path first; too deep is not looked at
        exe(&home, "Downloads/a/b/c/d/e/deep");
        assert_eq!(find_exe(&home, &[]), Some(games));
        // a hint, as the file or as its folder; a stale one is skipped
        assert_eq!(
            find_exe(
                &home,
                &[home.join("gone.exe"), backup.parent().unwrap().to_owned()]
            ),
            Some(backup.clone())
        );
        assert_eq!(find_exe(&home, &[backup.clone()]), Some(backup));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_script_gets_the_env_and_its_output_is_logged() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-game");
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("run.sh");
        std::fs::write(
            &script,
            "echo \"got $LARP_REFLEX $1\"; echo oops >&2; exit 3\n",
        )
        .unwrap();
        let env = [("LARP_REFLEX".to_owned(), "boost".to_owned())];
        let log = dir.join("play.log");
        let status = spawn(&script, &[Path::new("game.exe")], &env, &log, false, None)
            .unwrap()
            .wait()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        assert_eq!(tail(&log, 2), "got boost game.exe\noops");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stderr_goes_to_its_own_log_and_the_last_one_is_kept() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-crash-log");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("run.sh");
        std::fs::write(&script, "echo out; echo \"err $1\" >&2\n").unwrap();
        let (log, crash) = (dir.join("play.log"), dir.join("sub/stderr-x.log"));
        for run in ["one", "two"] {
            let args = [Path::new(run)];
            spawn(&script, &args, &[], &log, false, Some(&crash))
                .unwrap()
                .wait()
                .unwrap();
        }
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        assert_eq!(read(&log), "out\n");
        assert_eq!(read(&crash), "err two\n");
        assert_eq!(read(&dir.join("sub/stderr-x.log.1")), "err one\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn color_codes_are_not_shown() {
        assert_eq!(
            without_colors("\x1b[2m12:00\x1b[0m \x1b[32mINFO\x1b[0m ok"),
            "12:00 INFO ok"
        );
    }

    #[test]
    fn gamemoderun_is_found_only_when_it_is_on_the_path() {
        assert!(on_path("bash"));
        assert!(!on_path("no-such-program-here"));
    }
}
