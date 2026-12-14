//! Game Settings: LARP's video controls, grouped by how they affect the picture.

use super::{Action, App, MenuRow, PickFor, short};
use crate::style::{Control, Event, shown};
use launcher::runtime::larp::{
    env,
    ini::{self, Doc, Item, Kind},
};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

#[derive(Default)]
pub(super) struct Settings {
    path: Option<PathBuf>,
    modified: Option<SystemTime>,
    doc: Doc,
    problem: Option<String>,
    looked: Option<Instant>,
}
impl Settings {
    /// Reads the file again when it changed, looking once a second.
    pub(super) fn refresh(&mut self, data_home: &Path) {
        if self
            .looked
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.looked = Some(Instant::now());
        let path = env::find_settings(data_home);
        let modified = path
            .as_ref()
            .and_then(|p| p.metadata().ok()?.modified().ok());
        if path == self.path
            && modified == self.modified
            && (path.is_some() || self.problem.is_some())
        {
            return;
        }
        (self.path, self.modified) = (path, modified);
        let read = match &self.path {
            None => Err(format!(
                "No game settings under {} yet. Start the game once to create them.",
                short(data_home)
            )),
            Some(path) => std::fs::read(path)
                .map_err(anyhow_text)
                .and_then(|bytes| ini::parse(&bytes).map_err(anyhow_text))
                .map_err(|error| format!("{}: {error}", short(path))),
        };
        (self.doc, self.problem) = match read {
            Ok(doc) => (doc, None),
            Err(problem) => (Doc::default(), Some(problem)),
        };
    }

    pub(super) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// The sections that have keys.
    pub(super) fn tabs(&self) -> Vec<String> {
        vec!["Video".to_owned()]
    }

    pub(super) fn has_env(&self, var: &str) -> bool {
        self.doc.items.iter().any(|item| item.env.as_deref() == Some(var))
    }
}

fn anyhow_text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn choices(item: &Item) -> Vec<String> {
    match &item.kind {
        Kind::Slider(c) | Kind::Pick(c) => c.clone(),
        Kind::Folder => vec!["default".to_owned()],
        Kind::Unknown => Vec::new(),
    }
}

fn position(choices: &[String], value: &str) -> Option<usize> {
    choices.iter().position(|c| c.eq_ignore_ascii_case(value))
}

fn slider_axis(choices: &[String]) -> Vec<String> {
    let mut axis: Vec<_> = choices
        .iter()
        .filter(|value| !value.eq_ignore_ascii_case("default"))
        .cloned()
        .collect();
    axis.sort_by(|a, b| slider_number(a).total_cmp(&slider_number(b)));
    axis
}

fn slider_number(value: &str) -> f64 {
    match value.to_ascii_lowercase().as_str() {
        "off" | "none" => 0.0,
        _ => value
            .trim_end_matches(['x', '%'])
            .parse()
            .unwrap_or(f64::INFINITY),
    }
}

fn empty_slider_value(value: &str) -> bool {
    matches!(value.to_ascii_lowercase().as_str(), "off" | "none")
        || value.parse::<f64>().is_ok_and(|n| n == 0.0)
}

fn unknown_default_step(axis: &[String]) -> usize {
    axis.iter()
        .position(|value| value == "1")
        .unwrap_or(axis.len() / 2)
}

fn step_slider(axis: &[String], now: Option<usize>, by: i32) -> usize {
    now.map_or_else(
        || unknown_default_step(axis),
        |index| (index as i32 + by).clamp(0, axis.len() as i32 - 1) as usize,
    )
}

/// Explicit defaults documented in GPT-Next's settings definitions.
fn documented_default(key: &str) -> Option<&'static str> {
    match key {
        "motion_blur_limit" => Some("16"),
        "motion_blur_scale" => Some("1"),
        "gamma" => Some("15"),
        _ => None,
    }
}

fn group(section: &str) -> Option<&'static str> {
    match section {
        "picture" => None,
        "untested" => Some("Untested"),
        "layer" => Some("Graphics cache"),
        _ => Some("Other"),
    }
}

fn hidden_setting(key: &str, generation: Option<&str>) -> bool {
    key == "frame_generator" && generation.is_some_and(|value| value.eq_ignore_ascii_case("off"))
}

fn setting_value_from_env(key: &str, value: &str) -> Option<&'static str> {
    match (key, value) {
        ("texture_detail", "0") => Some("full"),
        ("texture_detail", "1") => Some("1 level down"),
        ("texture_detail", "2") => Some("2 levels down"),
        _ => None,
    }
}

fn env_value_from_setting(key: &str, value: &str) -> String {
    match (key, value) {
        ("texture_detail", "full") => "0".to_owned(),
        ("texture_detail", "1 level down") => "1".to_owned(),
        ("texture_detail", "2 levels down") => "2".to_owned(),
        _ => value.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Settings, documented_default, env_value_from_setting, group, setting_value_from_env,
        hidden_setting, slider_axis, step_slider, unknown_default_step,
    };

    const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/settings.ini");

    #[test]
    fn video_contains_the_advanced_and_graphics_cache_sections() {
        let mut settings = Settings::default();
        assert_eq!(settings.tabs(), ["Video"]);
        settings.doc = launcher::runtime::larp::ini::parse(FIXTURE).unwrap();
        assert_eq!(settings.tabs(), ["Video"]);
        assert_eq!(group("picture"), None);
        assert_eq!(group("untested"), Some("Untested"));
        assert_eq!(group("layer"), Some("Graphics cache"));
        for var in [
            "LARP_FRAME_RATE",
            "LARP_UPSCALER",
            "LARP_UPSCALER_SCALE",
            "LARP_FRAME_GENERATION",
            "LARP_FRAME_GENERATOR",
            "LARP_REFLEX",
            "LARP_TEXTURE_DETAIL",
        ] {
            assert!(settings.has_env(var), "{var}");
        }
    }

    #[test]
    fn texture_detail_maps_between_the_setting_and_launch_values() {
        for (env, setting) in [
            ("0", "full"),
            ("1", "1 level down"),
            ("2", "2 levels down"),
        ] {
            assert_eq!(setting_value_from_env("texture_detail", env), Some(setting));
            assert_eq!(env_value_from_setting("texture_detail", setting), env);
        }
    }

    #[test]
    fn the_generator_is_hidden_when_generation_is_off() {
        assert!(hidden_setting("frame_generator", Some("off")));
        assert!(!hidden_setting("frame_generator", Some("2x")));
        assert!(!hidden_setting("upscaler", Some("off")));
    }

    #[test]
    fn documented_slider_defaults_are_real_values_on_the_axis() {
        assert_eq!(documented_default("motion_blur_limit"), Some("16"));
        assert_eq!(documented_default("motion_blur_scale"), Some("1"));
        assert_eq!(documented_default("gamma"), Some("15"));
        let axis = slider_axis(
            &["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"].map(str::to_owned),
        );
        assert_eq!(axis, ["0.25", "0.5", "0.75", "1", "1.5", "2", "4"]);
        assert_eq!(axis.iter().position(|step| step == "1"), Some(3));
    }

    #[test]
    fn an_unknown_default_starts_at_one_or_the_middle() {
        let with_one = ["0.25", "1", "1.5", "2"].map(str::to_owned);
        let without_one = ["2", "4", "6", "8"].map(str::to_owned);
        assert_eq!(unknown_default_step(&with_one), 1);
        assert_eq!(unknown_default_step(&without_one), 2);
        assert_eq!(step_slider(&with_one, None, -1), 1);
        assert_eq!(step_slider(&with_one, None, 1), 1);
        assert_eq!(step_slider(&without_one, None, -1), 2);
        assert_eq!(step_slider(&without_one, None, 1), 2);
    }
}

impl App {
    pub(super) fn setting_rows(&self) -> Vec<MenuRow> {
        if self.settings.tabs().get(self.tab).is_none() {
            return Vec::new();
        }
        let running = self.game_running();
        let mut overrides = self.config.entry().launch.clone();
        overrides.extend(self.config.entry().custom.clone());
        let generation = self
            .settings
            .doc
            .items
            .iter()
            .find(|item| item.key == "frame_generation")
            .and_then(|item| {
                item.env
                    .as_deref()
                    .and_then(|var| {
                        env::effective(var, &overrides, &self.linux_env, &self.data_home)
                            .map(|(value, _)| value)
                    })
                    .or_else(|| {
                        (!item.value.eq_ignore_ascii_case("default")).then(|| item.value.clone())
                    })
            });
        let mut rows: Vec<MenuRow> = self.settings
            .doc
            .items
            .iter()
            .filter(|i| {
                (group(&i.section).is_some() || i.section == "picture")
                    && !hidden_setting(&i.key, generation.as_deref())
            })
            .map(|item| {
                let effective = item.env.as_ref().and_then(|var| {
                    Some((var, env::effective(var, &overrides, &self.linux_env, &self.data_home)?))
                });
                let env_value = effective.as_ref().map(|(_, (value, _))| {
                    setting_value_from_env(&item.key, value).map_or(value.as_str(), |mapped| mapped)
                });
                let is_default = item.value.eq_ignore_ascii_case("default");
                let default_value = is_default.then(|| documented_default(&item.key)).flatten();
                let actual = env_value.or(if is_default {
                    default_value
                } else {
                    Some(item.value.as_str())
                });
                let value = actual.map_or_else(|| "Default".to_owned(), shown);
                let control = match (&item.kind, &effective) {
                    (Kind::Slider(c), _) => {
                        let axis = slider_axis(c);
                        let index = actual.and_then(|actual| {
                            axis.iter().position(|step| step.eq_ignore_ascii_case(actual))
                        });
                        let empty = index.is_some_and(|i| empty_slider_value(&axis[i]));
                        Control::Slider { index, len: axis.len(), empty, text: value }
                    }
                    (Kind::Pick(_) | Kind::Folder, _) => Control::Pick(value),
                    (Kind::Unknown, _) => Control::Info(value),
                };
                let mut warnings = Vec::new();
                let flag = !warnings.is_empty();
                if running {
                    warnings.push(
                        "The game is running. Changing anything in its F10 menu now writes the whole file back and undoes changes made here."
                            .to_owned(),
                    );
                }
                let mut about = shown(&item.about);
                if item.kind == Kind::Folder {
                    about.push_str("\n\nPress Enter to choose a folder, ← → for the default.");
                }
                let mut footnote = String::from("Applies on next launch.");
                if item.effect.contains("next start") || item.effect.is_empty() {
                    footnote = "Applies on next launch.".to_owned();
                }
                if let Kind::Slider(c) | Kind::Pick(c) = &item.kind {
                    let list = if c.len() > 12 {
                        format!("{}, {} … {}", c[0], c[1], c[c.len() - 1])
                    } else {
                        c.join(", ")
                    };
                    footnote.push_str(&format!("\nValues: {}", shown(&list)));
                }
                footnote.push_str(&format!("\nKey: {}", item.key));
                if let Some(var) = &item.env {
                    footnote.push_str(&format!("\nVariable: {var}"));
                }
                let mut label = shown(&item.label);
                if item.key == "keep_graphics_pipelines" {
                    label = "Keep pipelines warm".to_owned();
                }
                MenuRow {
                    action: Action::Setting(item.key.clone()),
                    label,
                    control,
                    about,
                    warning: (!warnings.is_empty()).then(|| warnings.join("\n\n")),
                    flag,
                    footnote,
                    can_reset: !item.value.eq_ignore_ascii_case("default")
                        || item.env.as_ref().is_some_and(|var| {
                            self.config.entry().launch.contains_key(var)
                                || self.config.entry().custom.contains_key(var)
                        }),
                    group: group(&item.section).map(str::to_owned),
                }
            })
            .collect();
        let (cache_options, video_options): (Vec<_>, Vec<_>) = self
            .video_option_rows()
            .into_iter()
            .partition(|row| row.group.as_deref() == Some("Graphics cache"));
        rows.splice(0..0, video_options);
        rows.extend(cache_options);
        rows
    }

    pub(super) fn change_setting(&mut self, key: &str, event: Event) {
        let Some(item) = self.settings.doc.items.iter().find(|i| i.key == key) else {
            return;
        };
        let (item_env, item_value, is_slider, is_folder, choices) = (
            item.env.clone(),
            item.value.clone(),
            matches!(item.kind, Kind::Slider(_)),
            item.kind == Kind::Folder,
            choices(item),
        );
        let setting_env = item_env.as_deref();
        if matches!(event, Event::Reset) {
            let mut launcher_override = false;
            if let Some(var) = setting_env {
                let entry = self.config.entry_mut();
                launcher_override = entry.launch.remove(var).is_some() | entry.custom.remove(var).is_some();
                if launcher_override {
                    self.save_config();
                }
            }
            if !item_value.eq_ignore_ascii_case("default") {
                self.write_setting(key, "default");
            } else if launcher_override {
                self.message = "Reset to default.".to_owned();
            }
            return;
        }
        if choices.is_empty() {
            return;
        }
        let axis = is_slider.then(|| slider_axis(&choices));
        let len = choices.len() as i32;
        let effective_value = item_env.as_deref().and_then(|var| {
            let mut overrides = self.config.entry().launch.clone();
            overrides.extend(self.config.entry().custom.clone());
            env::effective(var, &overrides, &self.linux_env, &self.data_home)
                .map(|(value, _)| setting_value_from_env(key, &value).map_or(value, str::to_owned))
        });
        let current_value = effective_value.or_else(|| {
            if item_value.eq_ignore_ascii_case("default") {
                documented_default(key)
                    .map(str::to_owned)
                    .or_else(|| (!is_slider).then(|| "default".to_owned()))
            } else {
                Some(item_value.clone())
            }
        });
        let current = current_value.as_deref();
        let now = current.and_then(|value| position(&choices, value));
        let next = match event {
            Event::Set(i) => {
                if let Some(axis) = &axis {
                    i.min(axis.len() - 1)
                } else {
                    i.min(choices.len() - 1)
                }
            }
            Event::Activate if is_folder => {
                self.pick(PickFor::Setting(key.to_owned()));
                return;
            }
            Event::Activate if let Some(axis) = &axis => {
                step_slider(axis, current.and_then(|value| axis.iter().position(|step| step.eq_ignore_ascii_case(value))), 1)
            }
            Event::Activate => now.map_or(0, |i| (i + 1) % choices.len()),
            Event::Step(by) => match (now, is_slider) {
                (Some(_), true) => {
                    let axis = axis.as_ref().expect("slider axis");
                    let current = current.and_then(|value| axis.iter().position(|step| step.eq_ignore_ascii_case(value)));
                    step_slider(axis, current, by)
                }
                (Some(i), false) => (i as i32 + by).rem_euclid(len) as usize,
                (None, true) => {
                    let axis = axis.as_ref().expect("slider axis");
                    unknown_default_step(axis)
                }
                (None, false) => 0,
            },
            Event::Reset => unreachable!(),
        };
        let value = axis
            .as_ref()
            .map_or_else(|| choices[next].clone(), |axis| axis[next].clone());
        if let Some(var) = setting_env.filter(|_| !value.eq_ignore_ascii_case("default")) {
            let launch_value = env_value_from_setting(key, &value);
            let entry = self.config.entry_mut();
            if env::LAUNCH_OPTIONS.iter().any(|option| option.env == var) {
                entry.custom.remove(var);
                entry.launch.insert(var.to_owned(), launch_value);
            } else {
                entry.launch.remove(var);
                entry.custom.insert(var.to_owned(), launch_value);
            }
            self.save_config();
            self.message = format!("Set {key} to {value}.");
        } else if value.eq_ignore_ascii_case("default")
            && let Some(var) = setting_env
        {
            let entry = self.config.entry_mut();
            entry.launch.remove(var);
            entry.custom.remove(var);
            self.save_config();
            if !item_value.eq_ignore_ascii_case("default") {
                self.write_setting(key, "default");
            } else {
                self.message = "Reset to default.".to_owned();
            }
        } else if value != item_value {
            self.write_setting(key, &value);
        }
    }

    pub(super) fn write_setting(&mut self, key: &str, value: &str) {
        let Some(path) = self.settings.path.clone() else {
            return;
        };
        match ini::write(&path, key, value) {
            Ok(()) => self.message = format!("Saved {key} = {value}. Applies on next launch."),
            Err(error) => self.message = format!("Not saved: {error:#}"),
        }
        // show the file's new state at once
        self.settings.looked = None;
        self.settings.modified = None;
        self.settings.refresh(&self.data_home);
    }
}
