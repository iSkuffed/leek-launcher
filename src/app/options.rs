//! Launch Options: environment variables set on the game's process. They are
//! kept in the launcher's config; `linux.env` is never written.

use super::{Action, App, MenuRow};
use crate::style::{Control, Event};
use launcher::runtime::{
    Vars,
    larp::env::{self, LAUNCH_OPTIONS, LaunchOption},
};

/// Ordered amounts get a slider, names a picker.
fn is_amount(option: &LaunchOption) -> bool {
    matches!(option.env, "LARP_FRAME_GENERATION" | "LARP_FRAME_RATE")
}

impl App {
    /// What the game gets when the launcher leaves the variable alone.
    fn without_launcher(&self, var: &str) -> Option<(String, env::Source)> {
        env::effective(var, &Vars::new(), &self.linux_env, &self.data_home)
    }

    pub(super) fn option_rows(&self) -> Vec<MenuRow> {
        LAUNCH_OPTIONS
            .iter()
            .enumerate()
            .map(|(n, option)| {
                let chosen = self.config.entry().launch.get(option.env);
                let fallback = self.without_launcher(option.env);
                let text = match (chosen, &fallback) {
                    (Some(value), _) => value.clone(),
                    (None, Some((value, _))) => format!("auto ({value})"),
                    (None, None) => "auto".to_owned(),
                };
                let control = if is_amount(option) {
                    // step 0 is "auto"
                    let index = match chosen {
                        None => Some(0),
                        Some(v) => option.values.iter().position(|c| c == v).map(|i| i + 1),
                    };
                    Control::Slider {
                        index,
                        len: option.values.len() + 1,
                        text,
                    }
                } else {
                    Control::Pick(text)
                };
                let auto = match &fallback {
                    Some((value, source)) => format!("Auto here: {value}, from {}.", source.name()),
                    None => "Auto here: nothing is set, so LARP and your game settings decide."
                        .to_owned(),
                };
                MenuRow {
                    action: Action::Launch(n),
                    label: option.label.to_owned(),
                    control,
                    about: option.about.to_owned(),
                    warning: None,
                    flag: false,
                    footnote: format!("{auto}\nApplies on next launch.\nVariable: {}", option.env),
                }
            })
            .collect()
    }

    pub(super) fn change_option(&mut self, n: usize, event: Event) {
        let option = &LAUNCH_OPTIONS[n];
        // 0 is "auto", then the values
        let len = option.values.len() as i32 + 1;
        let now = self
            .config
            .entry()
            .launch
            .get(option.env)
            .and_then(|v| option.values.iter().position(|c| c == v))
            .map_or(0, |i| i as i32 + 1);
        let next = match event {
            Event::Set(i) => (i as i32).clamp(0, len - 1),
            Event::Step(by) if is_amount(option) => (now + by).clamp(0, len - 1),
            Event::Step(by) => (now + by).rem_euclid(len),
            Event::Activate => (now + 1) % len,
        };
        if next == now {
            return;
        }
        match next {
            0 => self.config.entry_mut().launch.remove(option.env),
            i => self.config.entry_mut().launch.insert(
                option.env.to_owned(),
                option.values[i as usize - 1].to_owned(),
            ),
        };
        self.save_config();
    }
}
