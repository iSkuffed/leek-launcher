//! The environment LARP starts with: the launch options, what LARP's
//! `linux.env` and `run.sh` set, and where LARP keeps its data.
//!
//! The launcher never writes `linux.env`. LARP's `linux/common.sh` keeps every
//! `LARP_*` variable its caller set over the file's, so launch options are
//! passed to `run.sh` as environment variables.
//!
//! Windows' `bin/launch.ps1` clears them instead, and reads `user.env` in
//! LARP's folder. There the launcher keeps its own lines at the end of that
//! file, between two comments; the player's lines are left alone.

use crate::{
    config::{home, xdg},
    host,
    runtime::{Runtime, Vars},
};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

pub struct LaunchOption {
    pub env: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    /// The accepted values; none: a text value.
    pub values: &'static [&'static str],
}

const ZERO_ONE: &[&str] = &["0", "1"];

/// Names and values from LARP's `settings.rs` and `docs/environment-variables.md`.
pub const LAUNCH_OPTIONS: &[LaunchOption] = &[
    LaunchOption {
        env: "LARP_FRAME_GENERATION",
        label: "Frame generation",
        about: "Pictures generated between the game's frames. Needs DLSS, FSR or DittoSR upscaling; FSR and DittoSR make one (2x).",
        values: &["off", "2x", "3x", "4x", "5x", "6x"],
    },
    LaunchOption {
        env: "LARP_FRAME_GENERATOR",
        label: "Frame generator",
        about: "What generates them: NVIDIA DLSS (RTX 40 and newer), AMD FSR, MVFG (LARP's own, any card) or DittoSR. A generator named here is not replaced if it fails.",
        values: &["dlss", "fsr", "mvfg", "ditto"],
    },
    LaunchOption {
        env: "LARP_UPSCALER",
        label: "Upscaler",
        about: "What upscales the picture in place of the game's own upscaler.",
        values: &["off", "dlss", "fsr", "dittosr"],
    },
    LaunchOption {
        env: "LARP_UPSCALER_SCALE",
        label: "Upscaler mode",
        about: "Render size while upscaling, per side: native 1, ultra quality 0.77, quality 0.667, balanced 0.58, performance 0.5, ultra performance 0.333.",
        values: &[
            "native",
            "ultra quality",
            "quality",
            "balanced",
            "performance",
            "ultra performance",
        ],
    },
    LaunchOption {
        env: "LARP_DLSS_PRESET",
        label: "DLSS preset",
        about: "The DLSS model preset asked of NVIDIA's library. J to M are the transformer models; LARP asks M when unset. Older letters may fall back to the DLL's default.",
        values: &[
            "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O",
        ],
    },
    LaunchOption {
        env: "LARP_REFLEX",
        label: "NVIDIA Reflex",
        about: "Starts each game tick as late as the card can take the frame, so input shows sooner. Boost also holds the card at its highest clock.",
        values: &["off", "on", "boost"],
    },
    LaunchOption {
        env: "LARP_FRAME_RATE",
        label: "Frame-rate cap",
        about: if cfg!(windows) {
            "Frames a second the game aims for. LARP asks for the number in its options.ini (60 as downloaded), so set it here rather than in the settings page."
        } else {
            "Frames a second the game aims for. LARP's Linux script asks for 60 unless told otherwise, so set it here rather than in the settings page."
        },
        values: &["30", "40", "60", "120", "240"],
    },
    LaunchOption {
        env: "LARP_TEXTURE_DETAIL",
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance, for a card whose memory fills. 0 is full, 1 is one level down, 2 is two levels down.",
        values: &["0", "1", "2"],
    },
    LaunchOption {
        env: "LARP_DISPLAY_MODE",
        label: "Display mode",
        about: "Borderless enters a frameless window covering its monitor at startup. LARP has no separate exclusive fullscreen.",
        values: &["windowed", "borderless"],
    },
    LaunchOption {
        env: "LARP_PRELOAD_THREADS",
        label: "Shader compile threads",
        about: "Sets how many background workers compile the game's shaders, the small programs that tell the graphics card how to draw, while it loads. More workers finish the first-run compile sooner but use more processor time and memory. Unset, LARP picks a count from your processor and RAM, which suits most PCs. Lower it only if the PC stutters or runs short of memory during that first compile.",
        values: &[],
    },
    LaunchOption {
        env: "LARP_PIPELINE_HOLD_PRIORITY",
        label: "Menu compile priority",
        about: "While the game sits at its menu during the first compile, this sets how much priority the compile workers get. Below keeps the rest of your PC responsive, so leave it there for everyday use. Normal makes the compile compete with everything else on the PC, which gave a gain of about 3% in one test. Only pick Normal if you want that small gain and nothing else runs alongside the game.",
        values: &["below", "normal"],
    },
    LaunchOption {
        env: "LARP_PIPELINE_BLOBS",
        label: "Keep compiled pipelines",
        about: if cfg!(windows) {
            "Yes saves the graphics setup the game has already built to disk, so later starts load it instead of building it again, which makes loading faster. No stops that, so everything is built again on every start, which is slower. Set it to No only if you see corrupted graphics."
        } else {
            "Yes saves the graphics setup the game has already built to disk, so later starts load it instead of building it again, which makes loading faster. No stops that, so everything is built again on every start, which is slower. This was a workaround for corrupted graphics from saved data on AMD cards with Mesa drivers, so set it to No only if you see that."
        },
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "LARP_LINUX_GPU",
        label: "GPU vendor",
        about: "Which graphics card brand the launcher sets the game up for. Leave it on Auto, which works out the card itself. On a PC with both an NVIDIA and an AMD card, Auto picks NVIDIA, so choose AMD to use the AMD card instead.",
        values: &["auto", "nvidia", "amd"],
    },
    LaunchOption {
        env: "LARP_LINUX_INHIBIT_IDLE",
        label: "Keep the screen awake",
        about: "Yes stops the screen from blanking or sleeping while the game runs. A game controller does not count as activity for this, so with No the screen can still blank while you play with one. Leave it on Yes unless you want the screen to turn off during play.",
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "PROTONPATH",
        label: "Proton Version",
        about: "Proton is the layer, made by Valve, that runs Windows games on Linux. This picks which of the Proton builds installed on this PC runs the game, from Steam's own and community ones such as GE-Proton. LARP Chooses lets LARP pick one that works with your graphics card.",
        values: &[],
    },
    LaunchOption {
        env: "VKD3D_CONFIG",
        label: "VKD3D config",
        about: "vkd3d-proton is the layer that turns the game's DirectX 12 graphics into Vulkan, the graphics system Linux drivers use. This box passes extra options to it, separated by commas. Leave it empty for normal play, and enter options only when a fix or troubleshooting step tells you to.",
        values: &[],
    },
    LaunchOption {
        env: "VKD3D_DEBUG",
        label: "VKD3D Log Level",
        about: "Sets how much detail vkd3d-proton, the DirectX 12 translation layer, writes to its log. None writes nothing extra; each step up adds more detail, from errors only up to trace, which can slow the game. Leave it on none for normal play, and raise it only when gathering information for a bug report or troubleshooting.",
        values: &["none", "err", "fixme", "warn", "info", "trace"],
    },
    LaunchOption {
        env: "PROTON_HIDE_NVIDIA_GPU",
        label: "Hide NVIDIA GPU",
        about: "Yes makes the game see an AMD card instead of the NVIDIA one in your PC, which also turns off NVIDIA-only features such as DLSS and Reflex. It is a troubleshooting trick for games that misbehave on NVIDIA cards. Leave it at No.",
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "PROTON_NO_ESYNC",
        label: "Esync",
        about: "Esync and fsync are faster ways for the game's threads to wait on each other. Esync is the older of the two. Turn it off only when a troubleshooting step asks you to.",
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "PROTON_NO_FSYNC",
        label: "Fsync",
        about: "Esync and fsync are faster ways for the game's threads to wait on each other. Fsync is newer and needs Linux kernel support. Turn it off only when a troubleshooting step asks you to.",
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "__GL_SHADER_DISK_CACHE",
        label: "NVIDIA shader cache",
        about: "Only matters with an NVIDIA card. Yes keeps the NVIDIA driver's own cache of compiled shaders on disk, so shaders it has already built load faster on later runs. LARP turns it on for NVIDIA cards. Set No only as a troubleshooting step, since the driver then builds every shader again each time.",
        values: ZERO_ONE,
    },
    LaunchOption {
        env: "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
        label: "NVIDIA Cache Cleanup",
        about: "Only matters with an NVIDIA card. Yes lets the driver trim its shader cache when it grows large. No keeps the cache from being trimmed, at the cost of more disk space. LARP turns cleanup off for NVIDIA cards; turn cleanup on only when troubleshooting.",
        values: ZERO_ONE,
    },
];

/// Whether an option is about Proton or Linux, which Windows has neither of.
pub fn linux_only(name: &str) -> bool {
    ["LARP_LINUX_", "PROTON", "VKD3D_", "__GL_"]
        .iter()
        .any(|start| name.starts_with(start))
}

/// The Proton builds installed for Steam (its own and community ones), newest
/// name first, each once.
pub fn installed_protons(home: &Path) -> Vec<PathBuf> {
    const ROOTS: [&str; 3] = [
        ".steam/steam",
        ".local/share/Steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ];
    let folders = ROOTS
        .iter()
        .flat_map(|root| {
            let root = home.join(root);
            [
                root.join("compatibilitytools.d"),
                root.join("steamapps/common"),
            ]
        })
        // inside Flatpak the system's own /usr is under /run/host
        .chain([PathBuf::from(if host::in_flatpak() {
            "/run/host/usr/share/steam/compatibilitytools.d"
        } else {
            "/usr/share/steam/compatibilitytools.d"
        })]);
    let mut found: Vec<PathBuf> = folders
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| {
            let dir = entry.ok()?.path();
            // the same build is often reached through two of Steam's links
            dir.join("proton")
                .is_file()
                .then(|| dir.canonicalize().unwrap_or(dir))
        })
        // the game is started outside the sandbox, so name the path as it is there
        .map(|dir| match dir.strip_prefix("/run/host") {
            Ok(rest) => Path::new("/").join(rest),
            Err(_) => dir,
        })
        .collect();
    found.sort_by(|a, b| {
        version_key(b.file_name())
            .cmp(&version_key(a.file_name()))
            .then_with(|| a.cmp(b))
    });
    found.dedup();
    found
}

/// A name split so that its numbers sort as numbers (11-17 after 11-5).
fn version_key(name: Option<&std::ffi::OsStr>) -> Vec<(u64, String)> {
    let name = name.and_then(|n| n.to_str()).unwrap_or("");
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .map(|part| {
            let at = part
                .find(|c: char| c.is_ascii_digit())
                .unwrap_or(part.len());
            let (word, rest) = part.split_at(at);
            let number = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            (number, word.to_owned())
        })
        .collect()
}

/// `NAME=value` lines of a shell env file such as `linux.env`, read for display.
// ponytail: only $HOME is expanded; other shell syntax is shown as written
pub fn parse_env_file(text: &str) -> Vars {
    let home = home().to_string_lossy().into_owned();
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line);
            let (name, value) = line.split_once('=')?;
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
            let value = value.trim();
            let value = match value.chars().next() {
                Some(quote @ ('"' | '\'')) => value[1..].split(quote).next().unwrap_or(""),
                _ => value.split(" #").next().unwrap_or("").trim_end(),
            };
            Some((
                name.to_owned(),
                value.replace("${HOME}", &home).replace("$HOME", &home),
            ))
        })
        .collect()
}

/// The file LARP reads as `linux.env`.
pub fn linux_env_path() -> PathBuf {
    std::env::var_os("LARP_LINUX_CONFIG").map_or_else(
        || xdg("XDG_CONFIG_HOME", ".config").join("larp/linux.env"),
        PathBuf::from,
    )
}

/// The variables of the user's `linux.env`; empty without the file. On
/// Windows, of the player's lines in the `user.env` in LARP's folder, `dir`.
pub fn linux_env(dir: Option<&Path>) -> Vars {
    if cfg!(windows) {
        return dir
            .and_then(|dir| std::fs::read_to_string(dir.join(USER_ENV)).ok())
            .map(|text| parse_user_env(&own_lines(&text)))
            .unwrap_or_default();
    }
    std::fs::read_to_string(linux_env_path())
        .map(|text| parse_env_file(&text))
        .unwrap_or_default()
}

const USER_ENV: &str = "user.env";
const BEGIN: &str =
    "# set by Leek Launcher: these lines, up to the end line, are written at each start";
const END: &str = "# end of what Leek Launcher set";

/// `user.env` as `launch.ps1` reads it: `NAME=value` taken as written.
fn parse_user_env(text: &str) -> Vars {
    text.lines()
        .filter_map(|line| {
            let (name, value) = line.trim().split_once('=')?;
            let (name, value) = (name.trim_end(), value.trim_start());
            if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
            let unquoted = ['"', '\'']
                .iter()
                .find_map(|&q| value.strip_prefix(q)?.strip_suffix(q));
            Some((name.to_owned(), unquoted.unwrap_or(value).to_owned()))
        })
        .collect()
}

/// `user.env` without the lines the launcher added.
fn own_lines(text: &str) -> String {
    let mut ours = false;
    let mut kept = String::new();
    for line in text.trim_start_matches('\u{feff}').lines() {
        match line {
            BEGIN => ours = true,
            END if ours => ours = false,
            _ if !ours => {
                kept.push_str(line);
                kept.push('\n');
            }
            _ => {}
        }
    }
    kept
}

/// `user.env`'s text with `vars` set at the end, so they win.
pub fn user_env_text(base: &str, vars: &Vars) -> String {
    let mut text = own_lines(base);
    // a value with a line break would be read as more lines
    let mut lines = vars
        .iter()
        .filter(|(_, value)| !value.contains(['\n', '\r']))
        .peekable();
    if lines.peek().is_some() {
        text.push_str(&format!("{BEGIN}\n"));
        for (name, value) in lines {
            text.push_str(&format!("{name}={value}\n"));
        }
        text.push_str(&format!("{END}\n"));
    }
    text
}

/// Writes text for Windows PowerShell, which takes a file without a mark for
/// the system's old character set.
pub(super) fn write_for_powershell(path: &Path, text: &str) -> std::io::Result<()> {
    let mark = if text.is_ascii() { "" } else { "\u{feff}" };
    std::fs::write(path, format!("{mark}{text}"))
}

/// Puts `vars` into the `user.env` in `dir`. A file that cannot be read as
/// UTF-8 is an error and stays as it is.
pub fn write_user_env(dir: &Path, vars: &Vars) -> std::io::Result<()> {
    let path = dir.join(USER_ENV);
    let old = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    let text = user_env_text(&old, vars);
    if text == old.trim_start_matches('\u{feff}') {
        return Ok(());
    }
    write_for_powershell(&path, &text)
}

/// A variable as the launcher's own environment has it. Windows' `launch.ps1`
/// clears every `LARP_*` there.
fn inherited(var: &str) -> Option<String> {
    if cfg!(windows) && var.starts_with("LARP_") {
        return None;
    }
    std::env::var(var).ok()
}

/// A variable as `run.sh` will see it before its own defaults.
fn lookup(var: &str, linux_env: &Vars) -> Option<String> {
    inherited(var)
        .or_else(|| linux_env.get(var).cloned())
        .filter(|v| !v.is_empty())
}

/// LARP's data home, `~/.local/share/larp` unless moved.
pub fn data_home(linux_env: &Vars, dir: Option<&Path>) -> PathBuf {
    // ponytail: Windows keeps data\ in LARP's own folder; a LARP_DATA_DIR moved
    // elsewhere in user.env is not followed
    if cfg!(windows)
        && let Some(dir) = dir
    {
        return dir.to_owned();
    }
    lookup("LARP_LINUX_DATA", linux_env)
        .or_else(|| lookup("LARP_HOME", linux_env))
        .map(|dir| dir.replace("$HOME", &home().to_string_lossy()).into())
        .unwrap_or_else(|| xdg("XDG_DATA_HOME", ".local/share").join("larp"))
}

/// `data/<title id>/settings.ini`, the newest if there are several titles.
pub fn find_settings(data_home: &Path) -> Option<PathBuf> {
    std::fs::read_dir(data_home.join("data"))
        .ok()?
        .filter_map(|entry| {
            let path = entry.ok()?.path().join("settings.ini");
            let changed: SystemTime = path.metadata().ok()?.modified().ok()?;
            Some((changed, path))
        })
        .max()
        .map(|(_, path)| path)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Launcher,
    Environment,
    LinuxEnv,
    RunScript,
}

impl Source {
    /// Short, for beside a value.
    pub fn tag(self) -> &'static str {
        match self {
            Source::Launcher => "LL",
            Source::Environment => "env",
            Source::LinuxEnv if cfg!(windows) => "user.env",
            Source::LinuxEnv => "environment",
            Source::RunScript => "LARP default",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Source::Launcher => "your launch options",
            Source::Environment => "the launcher's environment",
            Source::LinuxEnv if cfg!(windows) => "your user.env file",
            Source::LinuxEnv => "the environment",
            Source::RunScript => "LARP's defaults",
        }
    }
}

/// What Windows' `launch.ps1` shows as set: the frame-rate cap of its
/// `options.ini`, which sits in LARP's folder.
fn windows_default(var: &str, dir: &Path) -> Option<&'static str> {
    if var != "LARP_FRAME_RATE" {
        return None;
    }
    let text = std::fs::read_to_string(dir.join("options.ini")).unwrap_or_default();
    let set = text.lines().find_map(|line| {
        let line = line.split([';', '#']).next()?;
        let (key, value) = line.split_once('=')?;
        (key.trim() == "frame_rate").then(|| value.trim())
    });
    Some(match set {
        Some("30") => "30",
        Some("40") => "40",
        _ => "60",
    })
}

/// What `run.sh` sets on its own when a variable is still unset. It depends on
/// the card and on which upscaler DLLs are there.
fn run_script_default(var: &str, data_home: &Path, nvidia: bool) -> Option<&'static str> {
    let has = |dll: &str| data_home.join(dll).exists();
    let dlss = nvidia && has("dlss/nvngx_dlss.dll");
    match var {
        "LARP_FRAME_RATE" => Some("60"),
        "LARP_DISPLAY_MODE" => Some("windowed"),
        "LARP_DLSS_PRESET" => Some("M"),
        "LARP_TEXTURE_DETAIL" => Some("0"),
        "LARP_PIPELINE_BLOBS" => Some("1"),
        "LARP_PIPELINE_HOLD_PRIORITY" => Some("below"),
        "LARP_LINUX_INHIBIT_IDLE" => Some("1"),
        "__GL_SHADER_DISK_CACHE" if nvidia => Some("1"),
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP" if nvidia => Some("1"),
        "LARP_UPSCALER" if dlss => Some("dlss"),
        "LARP_UPSCALER_SCALE" if dlss => Some("balanced"),
        "LARP_REFLEX" if dlss => Some("boost"),
        "LARP_FRAME_GENERATION" if dlss && has("dlss/nvngx_dlssg.dll") => Some("2x"),
        "LARP_UPSCALER_SCALE" => Some("performance"),
        "LARP_REFLEX" => Some("on"),
        "LARP_FRAME_GENERATION" => Some("off"),
        _ => None,
    }
}

/// The environment variable value the game will start with, and who sets it.
/// `None`: nobody does, so `settings.ini` counts.
pub fn effective(
    var: &str,
    launch: &Vars,
    linux_env: &Vars,
    data_home: &Path,
    runtime: Runtime,
) -> Option<(String, Source)> {
    if let Some(value) = launch.get(var) {
        return Some((value.clone(), Source::Launcher));
    }
    if let Some(value) = inherited(var)
        && !value.is_empty()
    {
        return Some((value, Source::Environment));
    }
    if let Some(value) = linux_env.get(var).filter(|v| !v.is_empty()) {
        return Some((value.clone(), Source::LinuxEnv));
    }
    if cfg!(windows) {
        return windows_default(var, data_home).map(|v| (v.to_owned(), Source::RunScript));
    }
    let nvidia = Path::new("/proc/driver/nvidia/version").exists();
    // Vodka's run.sh sets no values of its own
    run_script_default(var, data_home, nvidia)
        .filter(|_| runtime == Runtime::Larp)
        .map(|v| (v.to_owned(), Source::RunScript))
}

/// Whether `name` can be a custom environment variable: a shell-style name
/// that is not one of the launch options, which have their own rows.
pub fn check_custom(name: &str, value: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let first = chars.next().ok_or("A name is needed.")?;
    if !(first.is_ascii_alphabetic() || first == '_')
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("Names are letters, digits and _, and do not start with a digit.".to_owned());
    }
    if LAUNCH_OPTIONS.iter().any(|o| o.env == name) {
        return Err(format!("{name} has its own row above."));
    }
    if value.contains('\0') {
        return Err("A value cannot hold a NUL character.".to_owned());
    }
    Ok(())
}

/// The names `linux.env` sets that no launch option has a row for.
pub fn extra_names(linux_env: &Vars) -> Vec<&str> {
    linux_env
        .keys()
        .map(String::as_str)
        .filter(|name| !LAUNCH_OPTIONS.iter().any(|o| o.env == *name))
        .collect()
}

/// Whether `value` is one `option` accepts.
pub fn check_value(option: &LaunchOption, value: &str) -> bool {
    if !option.values.is_empty() {
        return option.values.contains(&value);
    }
    match option.env {
        "LARP_PRELOAD_THREADS" => {
            matches!(value, "low" | "medium" | "med" | "high" | "max" | "full")
                || value.parse::<u8>().is_ok_and(|n| (1..=32).contains(&n))
        }
        _ => !value.is_empty() && !value.contains('\0'),
    }
}

/// Whether LARP's `common.sh` keeps a variable the caller set over the one in
/// `linux.env`. For every other variable `linux.env` is sourced over the
/// caller's.
pub fn survives_linux_env(name: &str) -> bool {
    name.starts_with("LARP_")
        || matches!(
            name,
            "WINEPREFIX"
                | "PROTONPATH"
                | "GAMEID"
                | "VKD3D_CONFIG"
                | "RADV_EXPERIMENTAL"
                | "AMD_VULKAN_ICD"
                | "VK_DRIVER_FILES"
                | "VK_ICD_FILENAMES"
        )
}

/// What to add to the launch script's environment.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub env: Vec<(String, String)>,
    /// Variables `linux.env` sets that LARP would let it win over the
    /// environment: they are passed in a copy of the file (`write_overlay`).
    pub overlay: Vars,
}

/// The variables to add to the launch script's environment: the launch
/// options, then the player's `custom` ones. `overrides` is the inherited
/// `WINEDLLOVERRIDES`, which VISE's proxy DLL is added to.
pub fn launch_env(
    launch: &Vars,
    custom: &Vars,
    linux_env: &Vars,
    vise: bool,
    overrides: Option<&str>,
) -> Added {
    let mut out: Vec<(String, String)> = LAUNCH_OPTIONS
        .iter()
        .filter_map(|option| {
            let value = launch.get(option.env)?;
            check_value(option, value).then(|| (option.env.to_owned(), value.clone()))
        })
        .collect();
    out.extend(
        custom
            .iter()
            .filter(|(name, value)| check_custom(name, value).is_ok())
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    let mut added = Added::default();
    for (name, value) in out {
        if survives_linux_env(&name) || !linux_env.contains_key(&name) {
            added.env.push((name, value));
        } else {
            added.overlay.insert(name, value);
        }
    }
    let out = &mut added.env;
    if vise {
        // Wine loads its own XInput unless told to try the one beside larp.exe
        const PROXY: &str = "xinput1_4=n,b";
        let value = match overrides.filter(|o| !o.is_empty()) {
            Some(o) if o.contains("xinput1_4") => o.to_owned(),
            Some(o) => format!("{o};{PROXY}"),
            None => PROXY.to_owned(),
        };
        out.push(("WINEDLLOVERRIDES".to_owned(), value));
    }
    added
}

/// `linux.env`'s text with `overlay` set at the end, so it wins.
pub fn overlay_text(base: &str, overlay: &Vars) -> String {
    let mut text = base.to_owned();
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str("# set in the launcher\n");
    for (name, value) in overlay {
        text.push_str(&format!("{name}='{}'\n", value.replace('\'', r"'\''")));
    }
    text
}

/// Writes that copy to `dir` and returns its path, to be named in
/// `LARP_LINUX_CONFIG`. The player's own `linux.env` is only read.
pub fn write_overlay(dir: &Path, overlay: &Vars) -> std::io::Result<PathBuf> {
    let base = std::fs::read_to_string(linux_env_path()).unwrap_or_default();
    std::fs::create_dir_all(dir)?;
    let path = dir.join("linux-overlay.env");
    std::fs::write(&path, overlay_text(&base, overlay))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> Vars {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn pairs(list: &[(String, String)]) -> Vec<(&str, &str)> {
        list.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
    }

    #[test]
    fn launch_env_passes_only_chosen_known_values() {
        let launch = vars(&[
            ("LARP_FRAME_GENERATION", "3x"),
            ("LARP_UPSCALER_SCALE", "ultra quality"),
            ("LARP_REFLEX", "sideways"),
            ("LD_PRELOAD", "evil.so"),
        ]);
        let none = Vars::new();
        assert_eq!(
            pairs(&launch_env(&launch, &none, &none, false, None).env),
            [
                ("LARP_FRAME_GENERATION", "3x"),
                ("LARP_UPSCALER_SCALE", "ultra quality")
            ]
        );
        assert_eq!(
            launch_env(&none, &none, &none, false, Some("dxgi=n,b")),
            Added::default()
        );
    }

    #[test]
    fn custom_names_are_checked_and_passed_after_the_options() {
        for ok in ["MANGOHUD", "_x", "a1"] {
            assert_eq!(check_custom(ok, "v"), Ok(()), "{ok}");
        }
        for bad in [
            "",
            "1A",
            "A-B",
            "A B",
            "A=B",
            "ÄB",
            "LARP_REFLEX",
            "VKD3D_CONFIG",
        ] {
            assert!(check_custom(bad, "v").is_err(), "{bad}");
        }
        assert!(check_custom("A", "x\0y").is_err());
        assert_eq!(check_custom("A", ""), Ok(()));
        let custom = vars(&[("MANGOHUD", "1"), ("A B", "x"), ("LARP_REFLEX", "on")]);
        let launch = vars(&[("LARP_REFLEX", "boost")]);
        assert_eq!(
            pairs(&launch_env(&launch, &custom, &Vars::new(), false, None).env),
            [("LARP_REFLEX", "boost"), ("MANGOHUD", "1")]
        );
    }

    #[test]
    fn vise_adds_its_dll_override_once() {
        let none = Vars::new();
        let value = |o| launch_env(&none, &none, &none, true, o).env.remove(0).1;
        assert_eq!(value(None), "xinput1_4=n,b");
        assert_eq!(value(Some("dxgi=n,b")), "dxgi=n,b;xinput1_4=n,b");
        assert_eq!(value(Some("xinput1_4=b")), "xinput1_4=b");
    }

    #[test]
    fn user_env_keeps_the_players_lines_and_the_launchers_come_after() {
        let mine = "# mine\nLARP_HDR=1\nDXVK_HUD = \"fps\"\n";
        let set = user_env_text(mine, &vars(&[("LARP_HDR", "0"), ("A", "x\ny")]));
        assert_eq!(set, format!("{mine}{BEGIN}\nLARP_HDR=0\n{END}\n"));
        // the next start replaces the launcher's lines, and only those
        let again = user_env_text(&set.replace('\n', "\r\n"), &vars(&[("B", "2")]));
        assert_eq!(again, format!("{mine}{BEGIN}\nB=2\n{END}\n"));
        assert_eq!(user_env_text(&again, &Vars::new()), mine);
        assert_eq!(
            parse_user_env(&own_lines(&set)),
            vars(&[("LARP_HDR", "1"), ("DXVK_HUD", "fps")])
        );
    }

    #[test]
    fn env_file_lines_are_read_like_the_shell_reads_the_simple_ones() {
        let parsed = parse_env_file(
            "# LARP_REFLEX=on\nexport LARP_UPSCALER=\"dlss\" # c\nLARP_FRAME_GENERATION=2x # c\n  LARP_UPSCALER_SCALE='ultra quality'\nnot a line\n",
        );
        assert_eq!(
            parsed,
            vars(&[
                ("LARP_UPSCALER", "dlss"),
                ("LARP_FRAME_GENERATION", "2x"),
                ("LARP_UPSCALER_SCALE", "ultra quality"),
            ])
        );
    }

    #[test]
    fn launch_options_win_over_linux_env() {
        let dir = Path::new("/nonexistent");
        let file = vars(&[("LARP_UPSCALER", "fsr")]);
        let launch = vars(&[("LARP_UPSCALER", "dlss")]);
        assert_eq!(
            effective("LARP_UPSCALER", &launch, &file, dir, Runtime::Larp),
            Some(("dlss".into(), Source::Launcher))
        );
        assert_eq!(run_script_default("LARP_UPSCALER", dir, true), None);
        assert_eq!(
            run_script_default("LARP_FRAME_RATE", dir, false),
            Some("60")
        );
    }

    #[test]
    fn linux_env_variables_without_builtin_rows_are_found() {
        let file = vars(&[
            ("LARP_TEXTURE_DETAIL", "0"),
            ("PROTON_ENABLE_NVAPI", "1"),
            ("MY_OWN", "x"),
        ]);
        let dir = Path::new("/nonexistent");
        let launch = vars(&[("LARP_TEXTURE_DETAIL", "2")]);
        assert_eq!(extra_names(&file), ["MY_OWN", "PROTON_ENABLE_NVAPI"]);
        assert_eq!(
            effective("PROTON_ENABLE_NVAPI", &Vars::new(), &file, dir, Runtime::Larp),
            Some(("1".into(), Source::LinuxEnv))
        );
        assert_eq!(
            effective("LARP_TEXTURE_DETAIL", &launch, &file, dir, Runtime::Larp),
            Some(("2".into(), Source::Launcher))
        );
        assert_eq!(effective("VKD3D_DEBUG", &Vars::new(), &file, dir, Runtime::Larp), None);
        // accepted values
        let option = |name| LAUNCH_OPTIONS.iter().find(|o| o.env == name).unwrap();
        assert!(check_value(option("LARP_TEXTURE_DETAIL"), "1"));
        assert!(!check_value(option("LARP_TEXTURE_DETAIL"), "full"));
        for ok in ["16", "max", "1", "32"] {
            assert!(check_value(option("LARP_PRELOAD_THREADS"), ok), "{ok}");
        }
        for bad in ["0", "33", "lots", ""] {
            assert!(!check_value(option("LARP_PRELOAD_THREADS"), bad), "{bad}");
        }
        assert!(check_value(option("VKD3D_CONFIG"), "fault,breadcrumbs"));
    }

    #[test]
    fn a_value_linux_env_would_override_goes_into_a_copy_of_it() {
        // LARP keeps LARP_* and a few more over linux.env's; nothing else
        let file = vars(&[
            ("PROTON_ENABLE_NVAPI", "1"),
            ("VKD3D_CONFIG", "fault"),
            ("LARP_REFLEX", "boost"),
            ("MY_OWN", "1"),
        ]);
        let launch = vars(&[
            ("PROTON_ENABLE_NVAPI", "0"),
            ("VKD3D_CONFIG", "x"),
            ("LARP_REFLEX", "on"),
        ]);
        let added = launch_env(&launch, &vars(&[("MY_OWN", "0")]), &file, false, None);
        assert_eq!(
            pairs(&added.env),
            [("LARP_REFLEX", "on"), ("VKD3D_CONFIG", "x")]
        );
        assert_eq!(added.overlay, vars(&[("MY_OWN", "0")]));
        let text = overlay_text("A=1", &vars(&[("PROTON_ENABLE_NVAPI", "it's 0")]));
        assert_eq!(
            text,
            "A=1\n# set in the launcher\nPROTON_ENABLE_NVAPI='it'\\''s 0'\n"
        );
    }
}
