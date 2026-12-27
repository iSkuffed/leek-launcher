//! What each run of the game came to: how long it lasted, how it ended, how
//! fast it was and with which settings, all read from the runtime's log.
//!
//! A run is marked open when it starts and filed once the game is gone, so one
//! that outlives the launcher is still recorded the next time it is opened.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write as _,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

/// Frames drawing less than this are a menu or a loading screen (LARP draws
/// the same line in its own session watch). They say nothing about speed.
const GAMEPLAY_DRAWS: f32 = 500.0;

const OPEN: &str = "run-open.json";
const RUNS: &str = "runs.jsonl";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Clean,
    /// The game ended with this exit code.
    Crashed(i32),
    DidNotStart,
    /// Ended without saying how: closed from outside, or the PC went down.
    Stopped,
}

/// What the launcher knows at the start of a run; the log knows the rest.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Open {
    pub started: u64,
    pub settings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    /// Seconds since 1970; also what tells runs apart.
    pub started: u64,
    pub seconds: u64,
    pub outcome: Outcome,
    /// Average frames a second in gameplay.
    pub fps: Option<f32>,
    /// The frame rate of the slowest 1% of frames.
    pub low_fps: Option<f32>,
    /// How much of the run `fps` was measured over.
    pub gameplay_seconds: u64,
    pub build: String,
    pub settings: BTreeMap<String, String>,
}

#[derive(Debug, Default)]
struct Report {
    exit: Option<i32>,
    fps: Option<f32>,
    low_fps: Option<f32>,
    windows: u64,
    build: String,
    settings: BTreeMap<String, String>,
}

/// The number right before `unit`.
fn before(line: &str, unit: &str) -> Option<f32> {
    let head = &line[..line.find(unit)?];
    head.rsplit([' ', '(']).next()?.parse().ok()
}

/// `text` without its first bracketed aside.
fn without_note(text: &str) -> String {
    match (text.find(" ("), text.find(')')) {
        (Some(open), Some(close)) if open < close => {
            format!("{}{}", &text[..open], &text[close + 1..])
        }
        _ => text.to_owned(),
    }
}

// Vodka used to log just build=..., then added version=... ahead of it.
// Keep the build ID so two builds of the same version stay distinguishable.
fn vodka_build(line: &str) -> Option<String> {
    let (_, fields) = line.split_once("vodka build ")?;
    let (version, id) = match fields.strip_prefix("version=") {
        Some(fields) => {
            let (version, id) = fields.split_once(" build=")?;
            (version.trim_matches('"'), id)
        }
        None => ("", fields.strip_prefix("build=")?),
    };
    let id = match id.trim_start().strip_prefix('"') {
        Some(quoted) => quoted.split_once('"')?.0,
        None => id.split_whitespace().next()?,
    };
    if id.is_empty() {
        return None;
    }
    Some(if version.is_empty() {
        format!("Vodka {id}")
    } else {
        format!("Vodka {version} ({id})")
    })
}

fn read_log(text: &str) -> Report {
    let mut report = Report::default();
    let (mut fps, mut slow, mut p99) = (Vec::new(), Vec::new(), None);
    let mut fixed_vars = Vec::new();
    let mut launch = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("[larp exited with code ") {
            report.exit = rest.split(']').next().and_then(|c| c.trim().parse().ok());
        } else if let Some(code) = line
            .strip_prefix("exit ")
            .and_then(|c| c.trim().parse().ok())
        {
            // how LARP's Windows launch.ps1 says it
            report.exit = Some(code);
        } else if let Some(rest) = line.strip_prefix("larp ") {
            if report.build.is_empty() {
                report.build = without_note(rest.trim());
            }
        } else if report.build.is_empty()
            && let Some(build) = vodka_build(line)
        {
            report.build = build;
        } else if let Some(rest) = line.strip_prefix("launch ") {
            let vars = rest.split_once(';').map_or("", |(_, vars)| vars);
            launch = vars
                .split_whitespace()
                .filter_map(|pair| pair.split_once('='))
                .filter(|(name, value)| *value != "<path>" && !name.starts_with("LARP_LINUX_"))
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
                .collect();
        } else if (line.starts_with("settings ") || line.contains(": settings "))
            && let Some((_, list)) = line.split_once(" options set: ")
        {
            // what is in settings.ini, then what the environment fixed over it
            for part in list.split("; ") {
                let part = part
                    .strip_prefix("fixed by the environment: ")
                    .unwrap_or(part);
                for pair in part.split(", ") {
                    let (pair, var) = pair.split_once(" (").unwrap_or((pair, ""));
                    if let Some((name, value)) = pair.split_once('=') {
                        report.settings.insert(name.to_owned(), value.to_owned());
                        fixed_vars.push(var.trim_end_matches(')').to_owned());
                    }
                }
            }
        } else if line.contains("times between presents over ") {
            p99 = line
                .split_once("99th ")
                .and_then(|(_, rest)| rest.split(',').next()?.trim().parse::<f32>().ok());
        } else if line.contains(" fps, ")
            && before(line, " draws/frame").is_some_and(|d| d >= GAMEPLAY_DRAWS)
            && let Some(rate) = before(line, " fps, ")
        {
            fps.push(rate);
            slow.extend(p99.take());
        }
    }
    // a variable the settings line already named would be listed twice
    for (name, value) in launch {
        if !fixed_vars.contains(&name) {
            let name = name.strip_prefix("LARP_").unwrap_or(&name).to_lowercase();
            report.settings.entry(name).or_insert(value);
        }
    }
    let mean = |v: &[f32]| (!v.is_empty()).then(|| v.iter().sum::<f32>() / v.len() as f32);
    report.windows = fps.len() as u64;
    report.fps = mean(&fps);
    report.low_fps = mean(&slow).filter(|ms| *ms > 0.0).map(|ms| 1000.0 / ms);
    report
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Marks a run as under way.
pub fn begin(state: &Path, open: &Open) -> std::io::Result<()> {
    std::fs::write(state.join(OPEN), serde_json::to_string(open)?)
}

pub fn is_open(state: &Path) -> bool {
    state.join(OPEN).is_file()
}

/// Files the open run from what `logs` say (on Windows the game's log and the
/// launch script's are apart). `failed` is whether the launch script itself
/// ended badly, when the launcher saw it end.
pub fn finish(state: &Path, logs: &[&Path], failed: bool) -> std::io::Result<()> {
    let marker = state.join(OPEN);
    let open = std::fs::read_to_string(&marker)?;
    // whatever happens next, this run is not tried again
    std::fs::remove_file(&marker)?;
    let open: Open = serde_json::from_str(&open)?;
    let (mut text, mut ended) = (String::new(), 0);
    for log in logs {
        let bytes = std::fs::read(log)?;
        text.push_str(&String::from_utf8_lossy(&bytes));
        text.push('\n');
        let at = std::fs::metadata(log)?.modified()?;
        ended = ended.max(at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    }
    let report = read_log(&crate::game::without_colors(&text));
    append(state, &run(open, ended, report, failed))
}

fn run(open: Open, ended: u64, report: Report, failed: bool) -> Run {
    let outcome = match report.exit {
        Some(0) => Outcome::Clean,
        Some(code) => Outcome::Crashed(code),
        None if failed && report.build.is_empty() => Outcome::DidNotStart,
        None => Outcome::Stopped,
    };
    let mut settings = report.settings;
    settings.extend(open.settings);
    Run {
        started: open.started,
        seconds: ended.saturating_sub(open.started),
        outcome,
        fps: report.fps,
        low_fps: report.low_fps,
        // LARP reports every five seconds
        gameplay_seconds: report.windows * 5,
        build: report.build,
        settings,
    }
}

fn append(state: &Path, run: &Run) -> std::io::Result<()> {
    std::fs::create_dir_all(state)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(state.join(RUNS))?;
    writeln!(file, "{}", serde_json::to_string(run)?)
}

/// Seconds since 1970 of the first time like `2026-12-14T19:12:11` (UTC, as
/// LARP logs it) in a line.
fn stamp(line: &str) -> Option<u64> {
    let time = line
        .split(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | 'T' | ':')))
        .find(|t| t.len() == 19 && t.as_bytes()[10] == b'T')?;
    let mut parts = time.split(['-', 'T', ':']).map(|p| p.parse::<i64>().ok());
    let mut next = || parts.next().flatten();
    let (year, month, day) = (next()?, next()?, next()?);
    let (hour, minute, second) = (next()?, next()?, next()?);
    // days since 1970 of a date (Howard Hinnant's days_from_civil), with the
    // year starting in March so the leap day is its last
    let year = year - i64::from(month < 3);
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second).ok()
}

/// Files runs from saved logs, leaving out any already recorded. Returns how
/// many were added.
pub fn import(state: &Path, logs: &[std::path::PathBuf]) -> std::io::Result<usize> {
    let mut known: Vec<(u64, u64)> = load(state)
        .iter()
        .map(|r| (r.started, r.started + r.seconds))
        .collect();
    let mut added = 0;
    for log in logs {
        let text = std::fs::read(log)?;
        let mut text = String::from_utf8_lossy(&text);
        if text.contains('\x1b') {
            text = crate::game::without_colors(&text).into();
        }
        let mut stamps = text.lines().filter_map(stamp);
        let Some(started) = stamps.next() else {
            continue;
        };
        let ended = stamps.next_back().unwrap_or(started);
        let report = read_log(&text);
        // one game runs at a time, so two runs that overlap are the same one
        let seen = known.iter().any(|&(a, b)| a <= ended && started <= b);
        if report.build.is_empty() || seen {
            continue;
        }
        let open = Open {
            started,
            ..Open::default()
        };
        append(state, &run(open, ended, report, false))?;
        known.push((started, ended));
        added += 1;
    }
    Ok(added)
}

/// Every recorded run, newest first. A damaged line is skipped.
pub fn load(state: &Path) -> Vec<Run> {
    let text = std::fs::read_to_string(state.join(RUNS)).unwrap_or_default();
    let mut runs: Vec<Run> = text
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    // imported runs are older than some already filed
    runs.sort_by_key(|run| std::cmp::Reverse(run.started));
    runs
}

/// The average frame rate of the runs that measured one, each counted by how
/// long it was measured.
pub fn average_fps<'a>(runs: impl IntoIterator<Item = &'a Run>) -> Option<f32> {
    let (sum, time) = runs
        .into_iter()
        .filter_map(|r| Some((r.fps?, r.gameplay_seconds as f32)))
        .fold((0.0, 0.0), |(sum, time), (fps, secs)| {
            (sum + fps * secs, time + secs)
        });
    (time > 0.0).then(|| sum / time)
}

fn local(at: u64) -> libc::tm {
    let at = at as libc::time_t;
    // SAFETY: both pointers are to live locals, and `tm` is plain data
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        #[cfg(not(windows))]
        libc::localtime_r(&at, &mut tm);
        #[cfg(windows)]
        libc::localtime_s(&mut tm, &at);
        tm
    }
}

/// "2026-12-21 01:34:05", in local time.
pub fn stamp_local(at: u64) -> String {
    let tm = local(at);
    format!(
        "{}-{:02}-{:02} {:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

pub fn same_day(a: u64, b: u64) -> bool {
    let (a, b) = (local(a), local(b));
    (a.tm_year, a.tm_yday) == (b.tm_year, b.tm_yday)
}

/// "Today", "Yesterday" or "Dec 12", in local time.
pub fn day(at: u64, now: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let tm = local(at);
    if same_day(at, now) {
        "Today".to_owned()
    } else if same_day(at, now.saturating_sub(24 * 60 * 60)) {
        "Yesterday".to_owned()
    } else {
        format!("{} {}", MONTHS[tm.tm_mon as usize % 12], tm.tm_mday)
    }
}

/// "Today 18:13", "Yesterday 09:00" or "Dec 12 21:05", in local time.
pub fn when(at: u64, now: u64) -> String {
    let tm = local(at);
    format!("{} {:02}:{:02}", day(at, now), tm.tm_hour, tm.tm_min)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
larp           build dev (not a release), commit abc
launch         --console series-s --execute; LARP_CACHE_DIR=<path> LARP_LINUX_GPU=nvidia LARP_REFLEX=boost LARP_DSTORAGE_WORKERS=10
settings       Z:\\settings.ini: 3 of 115 options set: language=en, frame_rate=60; fixed by the environment: frame_rate=30 (LARP_FRAME_RATE), reflex=boost (LARP_REFLEX)
\u{1b}[32m INFO\u{1b}[0m host: times between presents over 120 frames: shortest 8.4 ms, median 34.3, 95th percentile 84.4, 99th 200.0, longest 304.7; x
\u{1b}[32m INFO\u{1b}[0m host: 5.0 fps, 200.0 ms/frame (0.2 ms preparing), 1 draws/frame; y
\u{1b}[32m INFO\u{1b}[0m host: times between presents over 143 frames: shortest 26.3 ms, median 34.4, 95th percentile 39.8, 99th 40.0, longest 48.6; x
\u{1b}[32m INFO\u{1b}[0m host: \u{1b}[0m 28.0 fps, 35.7 ms/frame (1.4 ms preparing), 2971 draws/frame; y
\u{1b}[32m INFO\u{1b}[0m host: times between presents over 143 frames: shortest 26.3 ms, median 34.4, 95th percentile 39.8, 99th 60.0, longest 68.6; x
\u{1b}[32m INFO\u{1b}[0m host: 30.0 fps, 33.3 ms/frame (1.4 ms preparing), 5348 draws/frame; y
[larp exited with code 0]
";

    #[test]
    fn windows_exit_lines_and_log_times_are_read() {
        assert_eq!(read_log("exit 3\n").exit, Some(3));
        assert_eq!(read_log("exit early\n").exit, None);
        assert_eq!(stamp("2026-03-01T00:00:00Z x"), Some(1_772_323_200));
        assert_eq!(stamp("2028-02-29T23:59:59Z x"), Some(1_835_481_599));
    }

    #[test]
    fn vodkas_log_lines_carry_a_time_and_a_target() {
        let report = read_log(
            "2026-12-14T19:12:11.000000Z  INFO vodka: vodka build build=\"abc123\"\n\
             2026-12-14T19:12:12.000000Z  INFO larp_settings: settings Z:\\settings.ini: 1 of 115 options set: language=en\n\
             2026-12-14T19:12:17.000000Z  INFO larp_gpu: 61.5 fps, 2400 draws/frame\n",
        );
        assert_eq!(report.build, "Vodka abc123");
        assert_eq!(report.settings["language"], "en");
        assert_eq!(report.fps, Some(61.5));
    }

    #[test]
    fn versioned_vodka_builds_keep_the_version_and_the_build_id() {
        let report = read_log(
            "INFO vodka: vodka build version=\"0.9.2\" build=\"abc123\" profile=\"test\"\n\
             INFO vodka: vodka build build=\"later\"\n",
        );
        assert_eq!(report.build, "Vodka 0.9.2 (abc123)");
        assert!(read_log("INFO vodka: vodka build failed").build.is_empty());
    }

    #[test]
    fn importing_vodka_logs_reads_colored_fields_once() {
        let scratch = tempfile::tempdir().unwrap();
        let dir = scratch.path();
        let log = dir.join("vodka.log");
        std::fs::write(
            &log,
            "2026-12-14T19:12:11Z INFO vodka: vodka build \x1b[3mversion\x1b[0m=\"0.9.2\" \x1b[3mbuild\x1b[0m\x1b[2m=\x1b[0m\"abc123\"\n\
             2026-12-14T19:12:16Z INFO larp_gpu: 57.0 fps, 2400 draws/frame\n",
        )
        .unwrap();
        let logs = [log];
        assert_eq!(import(dir, &logs).unwrap(), 1);
        assert_eq!(import(dir, &logs).unwrap(), 0);
        let runs = load(dir);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].build, "Vodka 0.9.2 (abc123)");
        assert_eq!((runs[0].fps, runs[0].seconds), (Some(57.0), 5));
    }

    #[test]
    fn a_log_gives_gameplay_speed_exit_and_settings() {
        let report = read_log(LOG);
        assert_eq!(report.exit, Some(0));
        assert_eq!(report.build, "build dev, commit abc");
        // the menu window (1 draw) is left out
        assert_eq!(report.windows, 2);
        assert_eq!(report.fps, Some(29.0));
        assert_eq!(report.low_fps, Some(20.0));
        let pairs: Vec<(&str, &str)> = report
            .settings
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("dstorage_workers", "10"),
                ("frame_rate", "30"),
                ("language", "en"),
                ("reflex", "boost"),
            ]
        );
    }

    #[test]
    fn an_open_run_is_filed_once_and_read_back_newest_first() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-history");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("play.log");
        std::fs::write(&log, LOG).unwrap();
        for started in [1, 2] {
            let open = Open {
                started,
                ..Open::default()
            };
            begin(&dir, &open).unwrap();
            assert!(is_open(&dir));
            finish(&dir, &[&log], false).unwrap();
            assert!(!is_open(&dir));
        }
        std::fs::write(&log, "error: no proton\n").unwrap();
        let open = Open {
            started: 3,
            ..Open::default()
        };
        begin(&dir, &open).unwrap();
        finish(&dir, &[&log], true).unwrap();
        let runs = load(&dir);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0].outcome, Outcome::DidNotStart);
        assert_eq!((runs[1].started, runs[1].outcome), (2, Outcome::Clean));
        assert_eq!(average_fps(&runs), Some(29.0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_saved_log_is_imported_once_with_its_own_times() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-import");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("a.log");
        let timed = format!(
            "\u{1b}[2m2026-12-14T19:01:00.5Z\u{1b}[0m up\n{LOG}\u{1b}[2m2026-12-14T19:12:11.8Z\u{1b}[0m end\n"
        );
        std::fs::write(&log, timed).unwrap();
        let logs = [log.clone(), log];
        assert_eq!(import(&dir, &logs).unwrap(), 1);
        assert_eq!(import(&dir, &logs).unwrap(), 0);
        let runs = load(&dir);
        assert_eq!((runs.len(), runs[0].seconds), (1, 671));
        assert_eq!(runs[0].started, 1_797_274_860);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
