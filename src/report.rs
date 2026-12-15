//! Anonymous run reports, which the player has to say Yes to, and the public
//! results they add up to. A report is made from one finished run and this
//! PC's hardware, sent once, and kept nowhere. The collector's source is in
//! `reports/`; what it accepts (`check` in `reports/src/reports.js`) is what
//! `Report` holds, and no more.

use crate::{
    history::{Outcome, Run},
    runtime::Runtime,
};
use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

/// The collector. Everything the launcher says to it starts with this.
pub const URL: &str = "https://leek-reports.leeklauncher.workers.dev/v1/";
/// A run shorter than this says too little to be worth a report.
pub const MIN_SECONDS: u64 = 60;
const CACHE: &str = "community.json";
/// How long a saved copy of the results is good for, in seconds.
pub const FRESH: u64 = 3600;

/// What one report holds. Every field is named in the collector's allowlist,
/// and a field without a value is `null`, never an empty text.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    v: u8,
    runtime: &'static str,
    runtime_version: String,
    os: String,
    gpu: String,
    driver: String,
    cpu: String,
    ram_gb: u32,
    proton: Option<String>,
    upscaler: Option<String>,
    frame_generator: Option<String>,
    fps_avg: Option<f64>,
    fps_low: Option<f64>,
    minutes: u32,
    outcome: &'static str,
}

impl Report {
    /// The JSON as it goes over the wire.
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The same JSON, with line breaks, for reading.
    pub fn pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// This PC, as the report names it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hardware {
    pub os: String,
    pub gpu: String,
    pub driver: String,
    pub cpu: String,
    pub ram_gb: u32,
}

/// `text` on one line, without control characters, at most `max` of the
/// collector's characters (it counts UTF-16 units), or `None` when nothing is left.
fn clean(text: &str, max: usize) -> Option<String> {
    let line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let mut out = String::new();
    let mut units = 0;
    for c in line.trim().chars() {
        units += c.len_utf16();
        if units > max {
            break;
        }
        out.push(c);
    }
    let out = out.trim_end().to_owned();
    (!out.is_empty()).then_some(out)
}

/// The frame rate to one decimal, when it is one the collector takes.
fn rate(fps: Option<f32>) -> Option<f64> {
    let fps = fps.filter(|f| f.is_finite() && (0.0..=1000.0).contains(f))?;
    Some(f64::from((fps * 10.0).round()) / 10.0)
}

fn runtime_id(run: &Run) -> Option<&'static str> {
    match run.settings.get("runtime")?.as_str() {
        "LARP" => Some("larp"),
        "Vodka" => Some("vodka"),
        _ => None,
    }
}

/// A setting of the run, unless it was left to the game.
fn chosen<'a>(run: &'a Run, name: &str) -> Option<&'a str> {
    run.settings
        .get(name)
        .map(String::as_str)
        .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("default"))
}

/// The report of `run` on `hardware`, or why there is none.
pub fn build(run: &Run, hardware: &Hardware) -> Result<Report, String> {
    if run.seconds < MIN_SECONDS {
        return Err("The run was shorter than a minute, so no report is made for it.".to_owned());
    }
    let runtime = runtime_id(run).ok_or("The run does not say which runtime played it.")?;
    let pc = |text: &str, max| clean(text, max);
    let (Some(os), Some(gpu), Some(cpu)) = (
        pc(&hardware.os, 60),
        pc(&hardware.gpu, 80),
        pc(&hardware.cpu, 80),
    ) else {
        return Err(
            "This PC's system, graphics card or processor could not be read, so no report is made."
                .to_owned(),
        );
    };
    if hardware.ram_gb == 0 {
        return Err("This PC's memory size could not be read, so no report is made.".to_owned());
    }
    // the proton setting names a build; "LARP Chooses" says nobody did
    let proton = chosen(run, "proton")
        .filter(|p| !p.ends_with(" Chooses"))
        .and_then(|p| clean(p, 60));
    let generation = chosen(run, "frame_generation");
    let frame_generator = if generation.is_some_and(|g| g.eq_ignore_ascii_case("off")) {
        Some("off")
    } else {
        chosen(run, "frame_generator")
    };
    Ok(Report {
        v: 1,
        runtime,
        runtime_version: clean(&run.build, 40).unwrap_or_else(|| "unknown".to_owned()),
        os,
        gpu,
        driver: clean(&hardware.driver, 40).unwrap_or_else(|| "unknown".to_owned()),
        cpu,
        ram_gb: hardware.ram_gb.min(2048),
        proton,
        upscaler: chosen(run, "upscaler").and_then(|u| clean(u, 40)),
        frame_generator: frame_generator.and_then(|g| clean(g, 40)),
        fps_avg: rate(run.fps),
        fps_low: rate(run.low_fps),
        minutes: u32::try_from(run.seconds / 60).unwrap_or(1440).min(1440),
        outcome: match run.outcome {
            Outcome::Clean => "clean",
            Outcome::Crashed(_) => "crashed",
            Outcome::DidNotStart => "did_not_start",
            Outcome::Stopped => "stopped",
        },
    })
}

/// A run to show what a report looks like when none has been recorded: the
/// hardware is this PC's, the rest are made-up examples.
pub fn sample(runtime: Runtime) -> Run {
    Run {
        started: 0,
        seconds: 30 * 60,
        outcome: Outcome::Clean,
        fps: Some(30.0),
        low_fps: Some(20.0),
        gameplay_seconds: 25 * 60,
        build: "sample".to_owned(),
        settings: [("runtime".to_owned(), runtime.name().to_owned())].into(),
    }
}

/// Whether a finished run is one the player may be asked about or sent for:
/// long enough, and says which runtime it was.
pub fn worth_reporting(run: &Run) -> bool {
    run.seconds >= MIN_SECONDS && runtime_id(run).is_some()
}

/// The report's JSON when the player said Yes, and nothing otherwise. The
/// only way a report reaches the network passes through here.
pub fn to_send(share: Option<bool>, run: &Run, hardware: &Hardware) -> Option<String> {
    if share != Some(true) {
        return None;
    }
    build(run, hardware).ok().map(|report| report.json())
}

/// Sends `run`'s report through `post`, when the player said Yes.
pub fn submit(
    share: Option<bool>,
    run: &Run,
    hardware: &Hardware,
    post: impl FnOnce(&str) -> Result<()>,
) {
    if let Some(body) = to_send(share, run, hardware) {
        // once; a report that does not arrive is not kept for later
        let _ = post(&body);
    }
}

/// One try, a few seconds at most.
pub fn post(body: &str) -> Result<()> {
    crate::net::agent()
        .post(format!("{URL}report"))
        .config()
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .header("content-type", "application/json")
        .send(body)
        .context("sending the report")?;
    Ok(())
}

// ---------------------------------------------------------------- hardware

/// Runs a program on the host, and gives what it printed.
fn run_program(program: &str, args: &[&str]) -> Option<String> {
    let mut command = crate::host::command(program, &[]);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        // CREATE_NO_WINDOW
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
/// `/proc/cpuinfo`'s first processor name.
fn cpu_model(cpuinfo: &str) -> Option<String> {
    cpuinfo
        .lines()
        .find_map(|l| l.strip_prefix("model name"))
        .and_then(|l| l.split_once(':'))
        .and_then(|(_, name)| clean(name, 80))
}

#[cfg(not(windows))]
/// `/proc/meminfo`'s total memory, in whole gigabytes (1 GB = 1024 MB, rounded).
fn ram_gb(meminfo: &str) -> Option<u32> {
    let kb: u64 = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemTotal:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    u32::try_from((kb + 512 * 1024) / (1024 * 1024)).ok()
}

#[cfg(not(windows))]
/// `os-release`'s own name for the system.
fn os_name(os_release: &str) -> Option<String> {
    let value = |key: &str| {
        os_release
            .lines()
            .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
            .map(|v| v.trim().trim_matches('"').to_owned())
    };
    clean(&value("PRETTY_NAME").or_else(|| value("NAME"))?, 60)
}

#[cfg(not(windows))]
/// The version number in `/proc/driver/nvidia/version`'s first line.
fn nvidia_version(text: &str) -> Option<String> {
    text.lines()
        .next()?
        .split_whitespace()
        .find(|t| t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.'))
        .map(str::to_owned)
}

#[cfg(not(windows))]
/// The vendor's own short name for a PCI vendor id.
fn vendor_name(id: u32) -> Option<&'static str> {
    match id {
        0x10de => Some("NVIDIA"),
        0x1002 => Some("AMD"),
        0x8086 => Some("Intel"),
        _ => None,
    }
}

#[cfg(not(windows))]
/// The card's name in the line `lspci -mm` prints for it: the marketing name
/// in the last brackets ("GA106 [GeForce RTX 3060]"), else the whole name.
fn lspci_name(line: &str, vendor: u32) -> Option<String> {
    // slot "class" "vendor" "device" ...: the quotes cut it into parts
    let device = line.split('"').nth(5)?;
    let name = match (device.rfind('['), device.rfind(']')) {
        (Some(open), Some(close)) if open < close => &device[open + 1..close],
        _ => device,
    };
    // a list of models shares one entry: "RX 7800 XT / 7700 XT"
    let name = name.split(" / ").next().unwrap_or(name).trim();
    match vendor_name(vendor) {
        Some(vendor) if !name.to_lowercase().starts_with(&vendor.to_lowercase()) => {
            clean(&format!("{vendor} {name}"), 80)
        }
        _ => clean(name, 80),
    }
}

/// A graphics card the kernel lists.
#[cfg(not(windows))]
#[derive(Debug, PartialEq)]
struct Card {
    vendor: u32,
    driver: String,
    slot: String,
    /// Dedicated memory in bytes, where the driver says.
    memory: u64,
}

/// The card to name: an NVIDIA one first, then the one with the most
/// dedicated memory, which is the real card and not the one in the processor.
#[cfg(not(windows))]
fn best_card(mut cards: Vec<Card>) -> Option<Card> {
    cards.sort_by_key(|c| {
        (
            c.vendor != 0x10de,
            std::cmp::Reverse(c.memory),
            c.vendor == 0x8086,
        )
    });
    cards.into_iter().next()
}

#[cfg(not(windows))]
fn cards() -> Vec<Card> {
    let Ok(entries) = std::fs::read_dir("/sys/class/drm") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("card") && !name.contains('-')
        })
        .filter_map(|e| {
            let device = e.path().join("device");
            let read = |file: &str| std::fs::read_to_string(device.join(file)).ok();
            let hex = |text: String| u32::from_str_radix(text.trim().trim_start_matches("0x"), 16);
            // display controllers: 0x03xxxx
            if hex(read("class")?).ok()? >> 16 != 0x03 {
                return None;
            }
            let uevent = read("uevent")?;
            let field = |key: &str| {
                uevent
                    .lines()
                    .find_map(|l| l.strip_prefix(key)?.strip_prefix('='))
                    .map(str::to_owned)
            };
            Some(Card {
                vendor: hex(read("vendor")?).ok()?,
                driver: field("DRIVER").unwrap_or_default(),
                slot: field("PCI_SLOT_NAME")?,
                memory: read("mem_info_vram_total")
                    .and_then(|m| m.trim().parse().ok())
                    .unwrap_or(0),
            })
        })
        .collect()
}

#[cfg(not(windows))]
impl Hardware {
    pub fn detect() -> Self {
        let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
        let (gpu, driver) = Self::gpu_and_driver();
        Self {
            os: os_name(&read("/etc/os-release")).unwrap_or_default(),
            gpu,
            driver,
            cpu: cpu_model(&read("/proc/cpuinfo")).unwrap_or_default(),
            ram_gb: ram_gb(&read("/proc/meminfo")).unwrap_or(0),
        }
    }

    fn gpu_and_driver() -> (String, String) {
        let Some(card) = best_card(cards()) else {
            return Default::default();
        };
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        let mut driver = format!("{}, kernel {}", card.driver, kernel.trim());
        let mut gpu = None;
        if card.vendor == 0x10de {
            // the card's own name, and the driver's number
            gpu = run_program(
                "nvidia-smi",
                &["--query-gpu=name", "--format=csv,noheader"],
            )
            .and_then(|out| clean(out.lines().next()?, 80));
            let version = std::fs::read_to_string("/proc/driver/nvidia/version")
                .ok()
                .and_then(|text| nvidia_version(&text));
            if let Some(version) = version {
                driver = format!("NVIDIA {version}");
            }
        }
        let gpu = gpu.or_else(|| {
            let out = run_program("lspci", &["-mm", "-s", &card.slot])?;
            lspci_name(out.lines().next()?, card.vendor)
        });
        (gpu.unwrap_or_default(), driver)
    }
}

/// What Windows' `reg` and `ver` print, read; kept apart so it is tested everywhere.
#[cfg(any(windows, test))]
mod win_text {
    use super::clean;

    /// The text after `REG_SZ` of the first line of `reg query` output that has it.
    pub fn reg_value(output: &str) -> Option<String> {
        output
            .lines()
            .find_map(|l| l.split_once("REG_SZ"))
            .and_then(|(_, value)| clean(value, 80))
    }

    /// "Windows 11 (build 26100)" from what `ver` prints.
    pub fn os_name(ver: &str) -> Option<String> {
        let build: u32 = ver
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .find(|v| v.matches('.').count() >= 2)?
            .split('.')
            .nth(2)?
            .parse()
            .ok()?;
        Some(format!(
            "Windows {} (build {build})",
            if build >= 22000 { 11 } else { 10 }
        ))
    }

    /// NVIDIA's own number ("572.70") from Windows' ("32.0.15.7270").
    pub fn driver_name(vendor: &str, version: &str) -> String {
        if vendor.to_lowercase().contains("nvidia") {
            let digits: String = version
                .rsplit('.')
                .take(2)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            if digits.len() >= 5 {
                let (head, tail) = digits.split_at(digits.len() - 2);
                return format!("NVIDIA {}.{tail}", &head[head.len() - 3..]);
            }
        }
        version.to_owned()
    }
}

#[cfg(windows)]
mod windows {
    use super::{run_program, win_text::{driver_name, reg_value}};

    pub fn display_driver(card: &str) -> Option<String> {
        const CLASS: &str =
            r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
        for n in 0..8 {
            let key = format!("{CLASS}\\{n:04}");
            let Some(desc) = run_program("reg", &["query", &key, "/v", "DriverDesc"]) else {
                continue;
            };
            if reg_value(&desc).as_deref() == Some(card) {
                let version = run_program("reg", &["query", &key, "/v", "DriverVersion"])?;
                return Some(driver_name(card, &reg_value(&version)?));
            }
        }
        None
    }

    pub fn ram_gb() -> u32 {
        use windows_sys::Win32::System::SystemInformation::{
            GlobalMemoryStatusEx, MEMORYSTATUSEX,
        };
        // SAFETY: the struct is plain data with its length set, as the call asks
        unsafe {
            let mut status: MEMORYSTATUSEX = std::mem::zeroed();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut status) == 0 {
                return 0;
            }
            ((status.ullTotalPhys + (512 << 20)) >> 30) as u32
        }
    }
}

#[cfg(windows)]
impl Hardware {
    /// Best effort: Windows has no one place to ask, so what cannot be read is empty.
    pub fn detect() -> Self {
        let ver = run_program("cmd", &["/c", "ver"]).unwrap_or_default();
        let cpu = run_program(
            "reg",
            &[
                "query",
                r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
                "/v",
                "ProcessorNameString",
            ],
        )
        .and_then(|out| win_text::reg_value(&out))
        .unwrap_or_default();
        // the graphics card of a maker that makes real ones comes first
        let mut cards = crate::host::gpu_list();
        cards.sort_by_key(|c| {
            let c = c.to_lowercase();
            !(c.contains("nvidia") || c.contains("radeon") || c.contains("arc"))
        });
        let gpu = cards.into_iter().next().unwrap_or_default();
        Self {
            os: win_text::os_name(&ver).unwrap_or_else(|| "Windows".to_owned()),
            driver: windows::display_driver(&gpu).unwrap_or_default(),
            gpu,
            cpu,
            ram_gb: windows::ram_gb(),
        }
    }
}

// ----------------------------------------------------------------- results

/// What Leek Launcher players' runs came to, for one runtime on one graphics
/// card family. The collector lists a group only once enough runs agree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub runtime: String,
    pub gpu: String,
    pub runs: u32,
    pub fps_median: Option<f32>,
    pub fps_low_median: Option<f32>,
    /// 0 to 1: the share of runs that crashed or did not start.
    pub crash_rate: f32,
}

/// Another site's public numbers, kept apart from the groups.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outside {
    /// `viceboard`, `buildwatch` or `portwatch`.
    pub source: String,
    pub day: String,
    pub name: String,
    pub runs: Option<u32>,
    pub fps: Option<f32>,
    /// 1 to 5, ViceBoard's review average.
    pub rating: Option<f32>,
    /// 0 to 100, the site's own score.
    pub score: Option<f32>,
    /// Reviews that mention a crash.
    pub crashes: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Community {
    /// When it was read, in seconds since 1970.
    pub fetched: u64,
    pub updated: String,
    /// How many runs a group needs before it is listed.
    pub min_runs: u32,
    pub results: Vec<Group>,
    pub outside: Vec<Outside>,
}

pub fn load(state: &Path) -> Option<Community> {
    serde_json::from_slice(&std::fs::read(state.join(CACHE)).ok()?).ok()
}

pub fn fetch(state: &Path, now: u64) -> Result<Community> {
    let body = crate::net::agent()
        .get(format!("{URL}aggregates.json"))
        .config()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .call()
        .context("asking the collector for the results")?
        .into_body()
        .read_to_string()?;
    let community = parse(&body, now)?;
    // a copy that cannot be kept only costs the next start a request
    let _ = std::fs::write(state.join(CACHE), serde_json::to_vec(&community)?);
    Ok(community)
}

pub fn parse(json: &str, now: u64) -> Result<Community> {
    let mut community: Community =
        serde_json::from_str(json).context("the collector's results could not be read")?;
    anyhow::ensure!(community.min_runs > 0, "the collector's results are not in the expected form");
    community.fetched = now;
    Ok(community)
}

/// The collector's name for a card: `family` in `reports/src/reports.js`, so
/// this PC lands in the same group as everyone else's with the same card.
pub fn family(gpu: &str) -> String {
    let b = gpu.as_bytes();
    let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let starts = |at: usize, text: &str| {
        b.get(at..at + text.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(text.as_bytes()))
    };
    for start in 0..b.len() {
        if !word(b[start]) || (start > 0 && word(b[start - 1])) {
            continue;
        }
        let Some(maker) = [("RTX", "RTX"), ("GTX", "GTX"), ("RX", "RX"), ("Arc", "Arc")]
            .into_iter()
            .find(|(p, _)| starts(start, p))
        else {
            continue;
        };
        let mut at = start + maker.0.len();
        if b.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        if b.get(at) == Some(&b'-') {
            at += 1;
        }
        let digits = b[at.min(b.len())..]
            .iter()
            .take(4)
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits < 3 {
            continue;
        }
        let number = &gpu[at..at + digits];
        at += digits;
        let mut rest = at;
        if b.get(rest).is_some_and(u8::is_ascii_whitespace) {
            rest += 1;
        }
        let suffix = ["Ti", "XTX", "XT", "Super"]
            .into_iter()
            .find(|s| starts(rest, s))
            .map(|s| &gpu[rest..rest + s.len()]);
        return match suffix {
            Some(s) => format!("{} {number} {s}", maker.1),
            None => format!("{} {number}", maker.1),
        };
    }
    gpu.to_owned()
}

/// Which runtime Leek Launcher players' own results favour on this PC's
/// graphics card, with the evidence. Only when both runtimes have a listed
/// group for the card, and one has the higher median FPS and no more crashes
/// (or no fewer FPS and fewer crashes): a mixed result recommends nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    pub runtime: &'static str,
    pub line: String,
    /// Both runtimes' numbers, for the explanation.
    pub detail: String,
}

pub fn recommend(community: &Community, gpu: &str) -> Option<Advice> {
    let card = family(gpu);
    let group = |runtime: &str| {
        community
            .results
            .iter()
            .find(|g| g.runtime == runtime && g.gpu == card && g.runs >= community.min_runs)
    };
    let (larp, vodka) = (group("larp")?, group("vodka")?);
    let (la, va) = (larp.fps_median?, vodka.fps_median?);
    let (winner, name, other) = if la >= va && larp.crash_rate <= vodka.crash_rate && (la > va || larp.crash_rate < vodka.crash_rate) {
        (larp, "LARP", vodka)
    } else if va >= la && vodka.crash_rate <= larp.crash_rate && (va > la || vodka.crash_rate < larp.crash_rate) {
        (vodka, "Vodka", larp)
    } else {
        return None;
    };
    let said = |name: &str, g: &Group| {
        format!(
            "{name}: {:.1} FPS median, {:.0}% crashes over {} runs on {card} class cards",
            g.fps_median.unwrap_or_default(),
            g.crash_rate * 100.0,
            g.runs
        )
    };
    let other_name = if name == "LARP" { "Vodka" } else { "LARP" };
    Some(Advice {
        runtime: name,
        line: said(name, winner),
        detail: format!("{}. {}.", said(name, winner), said(other_name, other)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn hardware() -> Hardware {
        Hardware {
            os: "Fedora Linux 44 (Workstation Edition)".into(),
            gpu: "NVIDIA GeForce RTX 3060".into(),
            driver: "NVIDIA 580.65.06".into(),
            cpu: "AMD Ryzen 7 5800X3D 8-Core Processor".into(),
            ram_gb: 32,
        }
    }

    fn run() -> Run {
        let mut run = sample(Runtime::Larp);
        run.build = "build 1.2, commit abc".into();
        run.settings.extend(
            [
                ("proton", "GE-Proton10-4"),
                ("upscaler", "dlss"),
                ("frame_generation", "2x"),
                ("frame_generator", "dlss"),
            ]
            .map(|(k, v)| (k.to_owned(), v.to_owned())),
        );
        run
    }

    // The collector's `check`, `reports/src/reports.js`, in Rust, over the JSON as sent.
    fn accepted(json: &str) -> bool {
        let Ok(Value::Object(r)) = serde_json::from_str::<Value>(json) else {
            return false;
        };
        let text = |k: &str, max: usize| {
            r.get(k).and_then(Value::as_str).is_some_and(|s| {
                !s.is_empty() && s.encode_utf16().count() <= max && !s.chars().any(|c| c < ' ')
            })
        };
        let maybe = |k: &str, max| r.get(k).is_none_or(|v| v.is_null()) || text(k, max);
        let num = |k: &str| {
            r.get(k)
                .is_none_or(|v| v.is_null() || v.as_f64().is_some_and(|f| (0.0..=1000.0).contains(&f)))
        };
        let int = |k: &str, lo: i64, hi: i64| {
            r.get(k)
                .and_then(|v| v.is_i64().then(|| v.as_i64()).flatten())
                .is_some_and(|n| (lo..=hi).contains(&n))
        };
        let one_of = |k: &str, all: &[&str]| {
            r.get(k)
                .and_then(Value::as_str)
                .is_some_and(|s| all.contains(&s))
        };
        r.get("v").and_then(Value::as_i64) == Some(1)
            && one_of("runtime", &["larp", "vodka"])
            && one_of("outcome", &["clean", "crashed", "did_not_start", "stopped"])
            && text("runtime_version", 40)
            && text("os", 60)
            && text("gpu", 80)
            && text("driver", 40)
            && text("cpu", 80)
            && int("ram_gb", 1, 2048)
            && int("minutes", 0, 1440)
            && maybe("proton", 60)
            && maybe("upscaler", 40)
            && maybe("frame_generator", 40)
            && num("fps_avg")
            && num("fps_low")
    }

    #[test]
    fn a_report_is_what_the_collector_accepts() {
        let report = build(&run(), &hardware()).unwrap();
        let json = report.json();
        assert!(accepted(&json), "{json}");
        let value: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["runtime"], "larp");
        assert_eq!(value["minutes"], 30);
        assert_eq!(value["fps_avg"], 30.0);
        assert_eq!(value["proton"], "GE-Proton10-4");
        assert_eq!(value["frame_generator"], "dlss");
        // the shape is exactly the allowlist: nothing else is in it
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            [
                "cpu", "driver", "fps_avg", "fps_low", "frame_generator", "gpu", "minutes",
                "os", "outcome", "proton", "ram_gb", "runtime", "runtime_version", "upscaler", "v"
            ]
        );
        assert_eq!(serde_json::from_str::<Value>(&report.pretty()).unwrap(), value);
        // the collector's own rules say no to what it should
        assert!(!accepted(&json.replace("\"clean\"", "\"fine\"")));
        assert!(!accepted(&json.replace("\"upscaler\":\"dlss\"", "\"upscaler\":\"\"")));
    }

    #[test]
    fn nothing_known_is_null_and_never_an_empty_text() {
        let mut bare = run();
        bare.settings.retain(|k, _| k == "runtime");
        bare.fps = None;
        bare.low_fps = None;
        bare.build.clear();
        let json = build(&bare, &hardware()).unwrap().json();
        let value: Value = serde_json::from_str(&json).unwrap();
        for key in ["proton", "upscaler", "frame_generator", "fps_avg", "fps_low"] {
            assert!(value[key].is_null(), "{key} in {json}");
        }
        assert_eq!(value["runtime_version"], "unknown");
        assert!(accepted(&json));
        // left to the game, or to the runtime, is not a value
        let mut left = run();
        for (k, v) in [("proton", "LARP Chooses"), ("upscaler", "default"), ("frame_generator", "")] {
            left.settings.insert(k.into(), v.into());
        }
        left.settings.remove("frame_generation");
        let value: Value = serde_json::from_str(&build(&left, &hardware()).unwrap().json()).unwrap();
        for key in ["proton", "upscaler", "frame_generator"] {
            assert!(value[key].is_null(), "{key}");
        }
        // no frame generation says so
        left.settings.insert("frame_generation".into(), "off".into());
        let value: Value = serde_json::from_str(&build(&left, &hardware()).unwrap().json()).unwrap();
        assert_eq!(value["frame_generator"], "off");
    }

    #[test]
    fn odd_names_are_cleaned_to_fit() {
        let mut pc = hardware();
        pc.gpu = format!("NVIDIA\u{0}  GeForce\n{}", "RTX 9090 ".repeat(30));
        pc.cpu = "é".repeat(200);
        pc.ram_gb = 9999;
        let mut long = run();
        long.build = "x".repeat(100);
        long.seconds = 99_999;
        long.fps = Some(f32::NAN);
        long.low_fps = Some(5000.0);
        let json = build(&long, &pc).unwrap().json();
        assert!(accepted(&json), "{json}");
        let value: Value = serde_json::from_str(&json).unwrap();
        assert!(value["fps_avg"].is_null() && value["fps_low"].is_null());
        assert_eq!((value["ram_gb"].as_i64(), value["minutes"].as_i64()), (Some(2048), Some(1440)));
        assert!(value["gpu"].as_str().unwrap().starts_with("NVIDIA GeForce RTX 9090"));
    }

    #[test]
    fn short_runs_unknown_runtimes_and_unreadable_pcs_make_no_report() {
        let mut short = run();
        short.seconds = 59;
        assert!(build(&short, &hardware()).is_err());
        short.seconds = 60;
        assert!(build(&short, &hardware()).is_ok());
        let mut unknown = run();
        unknown.settings.remove("runtime");
        assert!(build(&unknown, &hardware()).is_err() && !worth_reporting(&unknown));
        assert!(worth_reporting(&run()));
        for pc in [
            Hardware { gpu: String::new(), ..hardware() },
            Hardware { os: " ".into(), ..hardware() },
            Hardware { cpu: String::new(), ..hardware() },
            Hardware { ram_gb: 0, ..hardware() },
        ] {
            assert!(build(&run(), &pc).is_err());
        }
        for (outcome, word) in [
            (Outcome::Crashed(3), "crashed"),
            (Outcome::DidNotStart, "did_not_start"),
            (Outcome::Stopped, "stopped"),
        ] {
            let mut ended = run();
            ended.outcome = outcome;
            assert!(build(&ended, &hardware()).unwrap().json().contains(word));
        }
    }

    #[test]
    fn nothing_is_sent_until_the_player_says_yes() {
        let sent = std::cell::RefCell::new(Vec::new());
        let post = |body: &str| {
            sent.borrow_mut().push(body.to_owned());
            Ok(())
        };
        for share in [None, Some(false)] {
            submit(share, &run(), &hardware(), post);
            assert_eq!(to_send(share, &run(), &hardware()), None);
        }
        assert!(sent.borrow().is_empty());
        submit(Some(true), &run(), &hardware(), post);
        assert_eq!(sent.borrow().len(), 1);
        assert!(accepted(&sent.borrow()[0]));
        // a run too short to report is not sent either
        let mut short = run();
        short.seconds = 10;
        submit(Some(true), &short, &hardware(), post);
        assert_eq!(sent.borrow().len(), 1);
        // and a failed send is not tried again
        let tries = std::cell::Cell::new(0);
        submit(Some(true), &run(), &hardware(), |_| {
            tries.set(tries.get() + 1);
            anyhow::bail!("offline")
        });
        assert_eq!(tries.get(), 1);
    }

    #[cfg(not(windows))]
    #[test]
    fn this_pc_is_read_from_the_systems_own_files() {
        assert_eq!(
            cpu_model("processor\t: 0\nmodel name\t: AMD  Ryzen 7 5800X3D 8-Core Processor \nmodel name\t: x\n").as_deref(),
            Some("AMD Ryzen 7 5800X3D 8-Core Processor")
        );
        assert_eq!(ram_gb("MemTotal:       32616932 kB\nMemFree: 1 kB\n"), Some(31));
        assert_eq!(ram_gb("MemTotal:       16384000 kB\n"), Some(16));
        assert_eq!(
            os_name("NAME=\"Fedora Linux\"\nPRETTY_NAME=\"Fedora Linux 44 (Workstation Edition)\"\n").as_deref(),
            Some("Fedora Linux 44 (Workstation Edition)")
        );
        assert_eq!(os_name("NAME=Arch\n").as_deref(), Some("Arch"));
        assert_eq!(
            nvidia_version("NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  580.65.06  Release Build\nGCC version: gcc 15.2.1\n").as_deref(),
            Some("580.65.06")
        );
        let line = r#"29:00.0 "VGA compatible controller" "NVIDIA Corporation" "GA106 [GeForce RTX 3060 Lite Hash Rate]" -ra1 -p00 "Gigabyte Technology Co., Ltd" "Device 4074""#;
        assert_eq!(lspci_name(line, 0x10de).as_deref(), Some("NVIDIA GeForce RTX 3060 Lite Hash Rate"));
        let amd = r#"03:00.0 "VGA compatible controller" "Advanced Micro Devices, Inc. [AMD/ATI]" "Navi 32 [Radeon RX 7700 XT / 7800 XT]" -rc1"#;
        assert_eq!(lspci_name(amd, 0x1002).as_deref(), Some("AMD Radeon RX 7700 XT"));
        let plain = r#"00:02.0 "VGA compatible controller" "Intel Corporation" "HD Graphics 630" -r04"#;
        assert_eq!(lspci_name(plain, 0x8086).as_deref(), Some("Intel HD Graphics 630"));
    }

    #[test]
    fn windows_text_is_read() {
        use super::win_text::*;
        let reg = "\nHKEY_LOCAL_MACHINE\\HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0\n    ProcessorNameString    REG_SZ    AMD Ryzen 7 5700X 8-Core Processor    \n\n";
        assert_eq!(reg_value(reg).as_deref(), Some("AMD Ryzen 7 5700X 8-Core Processor"));
        assert_eq!(reg_value("ERROR: not found"), None);
        assert_eq!(
            os_name("\r\nMicrosoft Windows [Version 10.0.26100.4349]\r\n").as_deref(),
            Some("Windows 11 (build 26100)")
        );
        assert_eq!(os_name("Microsoft Windows [Version 10.0.19045.5555]").as_deref(), Some("Windows 10 (build 19045)"));
        assert_eq!(os_name("nothing"), None);
        assert_eq!(driver_name("NVIDIA GeForce RTX 3060", "32.0.15.7270"), "NVIDIA 572.70");
        assert_eq!(driver_name("NVIDIA GeForce RTX 3060", "31.0.15.3623"), "NVIDIA 536.23");
        assert_eq!(driver_name("AMD Radeon RX 7800 XT", "32.0.21013.1000"), "32.0.21013.1000");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_card_named_is_the_real_one() {
        let card = |vendor, memory| Card { vendor, driver: String::new(), slot: format!("{vendor:x}"), memory };
        // laptop: the processor's own graphics and an NVIDIA card
        let best = best_card(vec![card(0x1002, 512 << 20), card(0x10de, 0)]).unwrap();
        assert_eq!(best.vendor, 0x10de);
        // desktop: two AMD parts, the one with its own memory wins
        let best = best_card(vec![card(0x1002, 512 << 20), card(0x1002, 16 << 30), card(0x8086, 0)]).unwrap();
        assert_eq!(best.memory, 16 << 30);
        assert!(best_card(Vec::new()).is_none());
    }

    #[test]
    fn a_card_is_in_the_same_family_as_the_collector_names_it() {
        for (gpu, family_name) in [
            ("NVIDIA GeForce RTX 4070 Laptop GPU", "RTX 4070"),
            ("NVIDIA GeForce RTX 3060 Lite Hash Rate", "RTX 3060"),
            ("NVIDIA GeForce RTX 4070 Ti SUPER", "RTX 4070 Ti"),
            ("nvidia geforce rtx 4070 super", "RTX 4070 super"),
            ("AMD Radeon RX 7800 XT", "RX 7800 XT"),
            ("AMD Radeon RX 7900 XTX", "RX 7900 XTX"),
            ("NVIDIA GeForce GTX1660 Ti", "GTX 1660 Ti"),
            ("Intel Arc 770", "Arc 770"),
            ("Intel Arc A770", "Intel Arc A770"),
            ("Intel HD Graphics 630", "Intel HD Graphics 630"),
            ("XRTX 4090 and RTX 5080", "RTX 5080"),
            ("RTX 40", "RTX 40"),
        ] {
            assert_eq!(family(gpu), family_name, "{gpu}");
        }
    }

    fn group(runtime: &str, runs: u32, fps: f32, crash: f32) -> Group {
        Group {
            runtime: runtime.into(),
            gpu: "RTX 3060".into(),
            runs,
            fps_median: Some(fps),
            fps_low_median: None,
            crash_rate: crash,
        }
    }

    #[test]
    fn a_runtime_is_recommended_only_on_clear_evidence() {
        let mut community = Community { min_runs: 5, ..Community::default() };
        let gpu = "NVIDIA GeForce RTX 3060";
        assert_eq!(recommend(&community, gpu), None);
        community.results = vec![group("larp", 12, 31.0, 0.04), group("vodka", 7, 24.0, 0.1)];
        let advice = recommend(&community, gpu).unwrap();
        assert_eq!(advice.runtime, "LARP");
        assert_eq!(advice.line, "LARP: 31.0 FPS median, 4% crashes over 12 runs on RTX 3060 class cards");
        assert!(advice.detail.contains("Vodka: 24.0 FPS median, 10% crashes over 7 runs"));
        // another card, too few runs, a mixed result and a tie say nothing
        assert_eq!(recommend(&community, "AMD Radeon RX 7800 XT"), None);
        community.results[1].runs = 4;
        assert_eq!(recommend(&community, gpu), None);
        community.results[1] = group("vodka", 7, 40.0, 0.1);
        assert_eq!(recommend(&community, gpu), None);
        community.results[1] = group("vodka", 7, 31.0, 0.04);
        assert_eq!(recommend(&community, gpu), None);
        community.results[1] = group("vodka", 9, 33.0, 0.0);
        assert_eq!(recommend(&community, gpu).unwrap().runtime, "Vodka");
        community.results[1].fps_median = None;
        assert_eq!(recommend(&community, gpu), None);
    }

    #[test]
    fn the_collectors_list_is_read_and_a_changed_one_is_an_error() {
        let json = r#"{"v":1,"updated":"2026-12-15T10:00:00Z","min_runs":5,
            "results":[{"runtime":"larp","gpu":"RTX 3060","runs":6,"fps_median":30.5,"fps_low_median":null,"crash_rate":0.17}],
            "outside":[{"source":"viceboard","day":"2026-12-15","name":"A","runs":10,"fps":31.2,"rating":4.1,"score":70,"crashes":2},
                       {"source":"buildwatch","day":"2026-12-15","name":"B","runs":null,"fps":null,"rating":null,"score":55.5,"crashes":null}]}"#;
        let community = parse(json, 9).unwrap();
        assert_eq!((community.fetched, community.min_runs), (9, 5));
        assert_eq!(community.results[0].fps_median, Some(30.5));
        assert_eq!(community.results[0].fps_low_median, None);
        assert_eq!(community.outside[0].crashes, Some(2));
        assert_eq!(community.outside[1].score, Some(55.5));
        assert!(parse("<html>", 0).is_err());
        assert!(parse(r#"{"results":"x"}"#, 0).is_err());
        // the empty list an unfilled collector gives
        let none = parse(r#"{"v":1,"updated":"x","min_runs":5,"results":[],"outside":[]}"#, 0).unwrap();
        assert!(none.results.is_empty());
        // kept and read back
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(CACHE), serde_json::to_vec(&community).unwrap()).unwrap();
        assert_eq!(load(dir.path()), Some(community));
    }
}
