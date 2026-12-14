//! The environment LARP starts with: the launch options, what LARP's
//! `linux.env` and `run.sh` set, and where LARP keeps its data.
//!
//! The launcher never writes `linux.env`. LARP's `linux/common.sh` keeps every
//! `LARP_*` variable its caller set over the file's, so launch options are
//! passed to `run.sh` as environment variables.

use crate::{
    config::{home, xdg},
    runtime::Vars,
};
use std::{
    path::{Path, PathBuf},
    time::SystemTime,
};

pub struct LaunchOption {
    pub env: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    pub values: &'static [&'static str],
}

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
        about: "Frames a second the game aims for. LARP's Linux script asks for 60 unless told otherwise, so set it here rather than in the settings page.",
        values: &["30", "40", "60", "120", "240"],
    },
];

/// `NAME=value` lines of a shell env file such as `linux.env`, read for display.
// ponytail: no shell expansion; a value like $HOME/x is shown as written
pub fn parse_env_file(text: &str) -> Vars {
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
            Some((name.to_owned(), value.to_owned()))
        })
        .collect()
}

/// The variables of the user's `linux.env`; empty without the file.
pub fn linux_env() -> Vars {
    let path = std::env::var_os("LARP_LINUX_CONFIG").map_or_else(
        || xdg("XDG_CONFIG_HOME", ".config").join("larp/linux.env"),
        PathBuf::from,
    );
    std::fs::read_to_string(path)
        .map(|text| parse_env_file(&text))
        .unwrap_or_default()
}

/// A variable as `run.sh` will see it before its own defaults.
fn lookup(var: &str, linux_env: &Vars) -> Option<String> {
    std::env::var(var)
        .ok()
        .or_else(|| linux_env.get(var).cloned())
        .filter(|v| !v.is_empty())
}

/// LARP's data home, `~/.local/share/larp` unless moved.
pub fn data_home(linux_env: &Vars) -> PathBuf {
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
    pub fn name(self) -> &'static str {
        match self {
            Source::Launcher => "your launch options",
            Source::Environment => "the launcher's environment",
            Source::LinuxEnv => "linux.env",
            Source::RunScript => "LARP's run.sh",
        }
    }
}

/// What `run.sh` sets on its own when a variable is still unset. It depends on
/// the card and on which upscaler DLLs are there.
fn run_script_default(var: &str, data_home: &Path, nvidia: bool) -> Option<&'static str> {
    let has = |dll: &str| data_home.join(dll).exists();
    let dlss = nvidia && has("dlss/nvngx_dlss.dll");
    match var {
        "LARP_FRAME_RATE" => Some("60"),
        "LARP_UPSCALER" if dlss => Some("dlss"),
        "LARP_UPSCALER_SCALE" if dlss => Some("balanced"),
        "LARP_REFLEX" if dlss => Some("boost"),
        "LARP_FRAME_GENERATION" if dlss && has("dlss/nvngx_dlssg.dll") => Some("2x"),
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
) -> Option<(String, Source)> {
    if let Some(value) = launch.get(var) {
        return Some((value.clone(), Source::Launcher));
    }
    if let Ok(value) = std::env::var(var)
        && !value.is_empty()
    {
        return Some((value, Source::Environment));
    }
    if let Some(value) = linux_env.get(var).filter(|v| !v.is_empty()) {
        return Some((value.clone(), Source::LinuxEnv));
    }
    let nvidia = Path::new("/proc/driver/nvidia/version").exists();
    run_script_default(var, data_home, nvidia).map(|v| (v.to_owned(), Source::RunScript))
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

/// The variables to add to the launch script's environment: the launch
/// options, then the player's `custom` ones. `overrides` is the inherited
/// `WINEDLLOVERRIDES`, which VISE's proxy DLL is added to.
pub fn launch_env(
    launch: &Vars,
    custom: &Vars,
    vise: bool,
    overrides: Option<&str>,
) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = LAUNCH_OPTIONS
        .iter()
        .filter_map(|option| {
            let value = launch.get(option.env)?;
            option
                .values
                .contains(&value.as_str())
                .then(|| (option.env.to_owned(), value.clone()))
        })
        .collect();
    out.extend(
        custom
            .iter()
            .filter(|(name, value)| check_custom(name, value).is_ok())
            .map(|(name, value)| (name.clone(), value.clone())),
    );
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
    out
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
        assert_eq!(
            pairs(&launch_env(&launch, &Vars::new(), false, None)),
            [
                ("LARP_FRAME_GENERATION", "3x"),
                ("LARP_UPSCALER_SCALE", "ultra quality")
            ]
        );
        assert!(launch_env(&Vars::new(), &Vars::new(), false, Some("dxgi=n,b")).is_empty());
    }

    #[test]
    fn custom_names_are_checked_and_passed_after_the_options() {
        for ok in ["MANGOHUD", "_x", "VKD3D_CONFIG", "a1"] {
            assert_eq!(check_custom(ok, "v"), Ok(()), "{ok}");
        }
        for bad in ["", "1A", "A-B", "A B", "A=B", "ÄB", "LARP_REFLEX"] {
            assert!(check_custom(bad, "v").is_err(), "{bad}");
        }
        assert!(check_custom("A", "x\0y").is_err());
        assert_eq!(check_custom("A", ""), Ok(()));
        let custom = vars(&[("MANGOHUD", "1"), ("A B", "x"), ("LARP_REFLEX", "on")]);
        let launch = vars(&[("LARP_REFLEX", "boost")]);
        assert_eq!(
            pairs(&launch_env(&launch, &custom, false, None)),
            [("LARP_REFLEX", "boost"), ("MANGOHUD", "1")]
        );
    }

    #[test]
    fn vise_adds_its_dll_override_once() {
        let none = Vars::new();
        let value = |o| launch_env(&none, &none, true, o).remove(0).1;
        assert_eq!(value(None), "xinput1_4=n,b");
        assert_eq!(value(Some("dxgi=n,b")), "dxgi=n,b;xinput1_4=n,b");
        assert_eq!(value(Some("xinput1_4=b")), "xinput1_4=b");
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
            effective("LARP_UPSCALER", &launch, &file, dir),
            Some(("dlss".into(), Source::Launcher))
        );
        assert_eq!(run_script_default("LARP_UPSCALER", dir, true), None);
        assert_eq!(
            run_script_default("LARP_FRAME_RATE", dir, false),
            Some("60")
        );
    }
}
