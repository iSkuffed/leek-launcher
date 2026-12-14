//! Game Settings: LARP's settings file, one tab for each of its sections.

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
        self.doc
            .sections
            .iter()
            .filter(|s| self.doc.items.iter().any(|i| i.section == s.name))
            .map(|s| s.name.clone())
            .collect()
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

#[cfg(test)]
mod tests {
    use super::{documented_default, slider_axis, step_slider, unknown_default_step};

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
        let tabs = self.settings.tabs();
        let Some(section) = tabs.get(self.tab) else {
            return Vec::new();
        };
        let section_about = self
            .settings
            .doc
            .sections
            .iter()
            .find(|s| &s.name == section)
            .map_or("", |s| s.about.as_str());
        let running = self.game_running();
        self.settings
            .doc
            .items
            .iter()
            .filter(|i| &i.section == section)
            .map(|item| {
                let effective = item.env.as_ref().and_then(|var| {
                    let launch = &self.config.entry().launch;
                    Some((var, env::effective(var, launch, &self.linux_env, &self.data_home)?))
                });
                let is_default = item.value.eq_ignore_ascii_case("default");
                let default_value = is_default.then(|| documented_default(&item.key)).flatten();
                let value = if let Some(default) = default_value {
                    shown(default)
                } else if is_default {
                    "Default".to_owned()
                } else {
                    shown(&item.value)
                };
                let control = match (&item.kind, &effective) {
                    // one place for it: the Launch Options page
                    (_, Some((_, (set, env::Source::Launcher)))) => {
                        Control::Info(format!("{} · Launch Options", shown(set)))
                    }
                    (Kind::Slider(c), _) => {
                        let axis = slider_axis(c);
                        let actual = if is_default {
                            default_value
                        } else {
                            Some(item.value.as_str())
                        };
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
                if let Some((var, (value, source))) = &effective {
                    warnings.push(if *source == env::Source::Launcher {
                        format!("Set to {} on the Launch Options page, so it is changed there, not here.", shown(value))
                    } else {
                        format!(
                            "Ignored for now: {} starts the game with {var}={value}, which wins over this setting.",
                            capital(source.name())
                        )
                    });
                }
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
                let mut footnote = String::from("Applies on next launch: LARP reads this file once, at start.");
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
                if !section_about.is_empty() {
                    footnote.push_str(&format!("\n\n{section_about}"));
                }
                MenuRow {
                    action: Action::Setting(item.key.clone()),
                    label: shown(&item.label),
                    control,
                    about,
                    warning: (!warnings.is_empty()).then(|| warnings.join("\n\n")),
                    flag,
                    footnote,
                    can_reset: !item.value.eq_ignore_ascii_case("default"),
                }
            })
            .collect()
    }

    pub(super) fn change_setting(&mut self, key: &str, event: Event) {
        let Some(item) = self.settings.doc.items.iter().find(|i| i.key == key) else {
            return;
        };
        if matches!(event, Event::Reset) {
            if !item.value.eq_ignore_ascii_case("default") {
                self.write_setting(key, "default");
            }
            return;
        }
        let choices = choices(item);
        if choices.is_empty() {
            return;
        }
        if let Some(var) = item
            .env
            .as_ref()
            .filter(|v| self.config.entry().launch.contains_key(*v))
        {
            self.message = format!("{var} is set on the Launch Options page: change it there.");
            return;
        }
        let slider = matches!(item.kind, Kind::Slider(_));
        let axis = slider.then(|| slider_axis(&choices));
        let len = choices.len() as i32;
        let now = position(&choices, &item.value);
        let next = match event {
            Event::Set(i) => {
                if let Some(axis) = &axis {
                    i.min(axis.len() - 1)
                } else {
                    i.min(choices.len() - 1)
                }
            }
            Event::Activate if item.kind == Kind::Folder => {
                self.pick(PickFor::Setting(key.to_owned()));
                return;
            }
            Event::Activate if let Some(axis) = &axis => {
                let current = if item.value.eq_ignore_ascii_case("default") {
                    documented_default(key).and_then(|v| axis.iter().position(|step| step == v))
                } else {
                    axis.iter()
                        .position(|step| step.eq_ignore_ascii_case(&item.value))
                };
                step_slider(axis, current, 1)
            }
            Event::Activate => now.map_or(0, |i| (i + 1) % choices.len()),
            Event::Step(by) => match (now, &item.kind) {
                (Some(_), Kind::Slider(_)) => {
                    let axis = axis.as_ref().expect("slider axis");
                    let current = if item.value.eq_ignore_ascii_case("default") {
                        documented_default(key).and_then(|v| axis.iter().position(|step| step == v))
                    } else {
                        axis.iter()
                            .position(|step| step.eq_ignore_ascii_case(&item.value))
                    };
                    step_slider(axis, current, by)
                }
                (Some(i), _) => (i as i32 + by).rem_euclid(len) as usize,
                (None, Kind::Slider(_)) => {
                    let axis = axis.as_ref().expect("slider axis");
                    unknown_default_step(axis)
                }
                (None, _) => 0,
            },
            Event::Reset => unreachable!(),
        };
        let value = axis
            .as_ref()
            .map_or_else(|| choices[next].clone(), |axis| axis[next].clone());
        if value != item.value {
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

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
