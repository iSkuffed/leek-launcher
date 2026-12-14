//! Running a runtime's script and reading what it logged.

use crate::detect;
use anyhow::{Context as _, Result};
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    os::unix::process::CommandExt as _,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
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
    places.extend(STEAM.iter().map(|s| (home.join(s), 2)));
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

/// Starts a script with its output going to `log`. It gets its own
/// process group, so closing or interrupting the launcher leaves the game be.
pub fn spawn(script: &Path, args: &[&Path], env: &[(String, String)], log: &Path) -> Result<Child> {
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::fs::File::create(log).with_context(|| format!("creating {}", log.display()))?;
    Command::new("bash")
        .arg(script)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(out)
        .process_group(0)
        .spawn()
        .with_context(|| format!("starting {}", script.display()))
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
    let text = read().unwrap_or_default();
    let mut last: Vec<&str> = text.lines().rev().take(lines).collect();
    last.reverse();
    last.join("\n")
}

#[cfg(test)]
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
        let status = spawn(&script, &[Path::new("game.exe")], &env, &log)
            .unwrap()
            .wait()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        assert_eq!(tail(&log, 2), "got boost game.exe\noops");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
