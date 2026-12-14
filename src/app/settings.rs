//! Game Settings: LARP's `settings.ini`, one tab for each of its sections.

use super::{Action, App, MenuRow, PickFor, short};
use crate::style::{self, Control, Event, shown};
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
                "No settings.ini under {} yet. Run the game once: LARP writes it on its first start.",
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
                let index = position(&choices(item), &item.value);
                let effective = item.env.as_ref().and_then(|var| {
                    let launch = &self.config.entry().launch;
                    Some((var, env::effective(var, launch, &self.linux_env, &self.data_home)?))
                });
                let value = shown(&item.value);
                let control = match (&item.kind, &effective) {
                    // one place for it: the Launch Options page
                    (_, Some((_, (set, env::Source::Launcher)))) => {
                        Control::Info(format!("{} · Launch Options", shown(set)))
                    }
                    (Kind::Slider(c), _) => Control::Slider {
                        index,
                        len: c.len(),
                        empty: usize::from(c.first().is_some_and(|first| style::is_neutral(first))),
                        text: value,
                    },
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
                }
            })
            .collect()
    }

    pub(super) fn change_setting(&mut self, key: &str, event: Event) {
        let Some(item) = self.settings.doc.items.iter().find(|i| i.key == key) else {
            return;
        };
        let choices = choices(item);
        if choices.is_empty() {
            return;
        }
        if let Some(var) = item.env.as_ref().filter(|v| self.config.entry().launch.contains_key(*v)) {
            self.message = format!("{var} is set on the Launch Options page: change it there.");
            return;
        }
        let len = choices.len() as i32;
        let now = position(&choices, &item.value);
        let next = match event {
            Event::Set(i) => i.min(choices.len() - 1),
            Event::Activate if item.kind == Kind::Folder => {
                self.pick(PickFor::Setting(key.to_owned()));
                return;
            }
            Event::Activate => now.map_or(0, |i| (i + 1) % choices.len()),
            Event::Step(by) => match (now, &item.kind) {
                // sliders stop at their ends, pickers go round
                (Some(i), Kind::Slider(_)) => (i as i32 + by).clamp(0, len - 1) as usize,
                (Some(i), _) => (i as i32 + by).rem_euclid(len) as usize,
                (None, _) => 0,
            },
        };
        let value = choices[next].clone();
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
