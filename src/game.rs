//! Running a runtime's script and reading what it logged.

use anyhow::{Context as _, Result};
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    os::unix::process::CommandExt as _,
    path::Path,
    process::{Child, Command, Stdio},
};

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
