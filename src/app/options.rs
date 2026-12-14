//! Launch Options: environment variables set on the game's process. They are
//! kept in the launcher's config and passed to the game.

use super::{Action, App, MenuRow};
use crate::style::{self, Control, Event, shown};
use eframe::egui::{self, Color32, Frame, Key, Margin, RichText, TextEdit, vec2};
use launcher::{
    game,
    runtime::{
        Vars,
        larp::env::{self, LAUNCH_OPTIONS, LaunchOption},
    },
};

/// Ordered amounts get a slider, names a picker.
fn is_amount(option: &LaunchOption) -> bool {
    matches!(option.env, "LARP_FRAME_GENERATION" | "LARP_FRAME_RATE")
}

fn slider_axis(values: &[String]) -> Vec<String> {
    let mut axis: Vec<_> = values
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

fn slider_index(axis: &[String], value: Option<&str>) -> Option<usize> {
    value.and_then(|value| {
        axis.iter()
            .position(|step| step.eq_ignore_ascii_case(value))
    })
}

fn unknown_default_step(axis: &[String]) -> usize {
    axis.iter()
        .position(|value| value == "1")
        .unwrap_or(axis.len() / 2)
}

fn step_axis(axis: &[String], now: usize, by: i32) -> usize {
    (now as i32 + by).clamp(0, axis.len() as i32 - 1) as usize
}

fn step_effective(axis: &[String], now: Option<usize>, by: i32) -> usize {
    now.map_or_else(
        || unknown_default_step(axis),
        |index| step_axis(axis, index, by),
    )
}

fn reset_override(launch: &mut Vars, custom: &mut Vars, var: &str) {
    launch.remove(var);
    custom.remove(var);
}

fn option_value_label(option: &LaunchOption, value: &str) -> String {
    if option.values.len() == 2 && option.values.contains(&"0") && option.values.contains(&"1") {
        return match value {
            "0" => "No".to_owned(),
            "1" => "Yes".to_owned(),
            _ => shown(value),
        };
    }
    if value.eq_ignore_ascii_case("err") {
        "Error".to_owned()
    } else {
        shown(value)
    }
}

/// Whether a launch option's row is left out: the frame generator means
/// nothing while frame generation is off.
fn is_hidden(var: &str, generation: Option<&str>) -> bool {
    var == "LARP_FRAME_GENERATOR" && generation.is_some_and(|g| g.eq_ignore_ascii_case("off"))
}

fn video_option_group(var: &str) -> Option<&'static str> {
    match var {
        "LARP_FRAME_GENERATION"
        | "LARP_FRAME_GENERATOR"
        | "LARP_UPSCALER"
        | "LARP_UPSCALER_SCALE"
        | "LARP_DLSS_PRESET"
        | "LARP_REFLEX"
        | "LARP_FRAME_RATE"
        | "LARP_TEXTURE_DETAIL"
        | "LARP_DISPLAY_MODE"
        | "LARP_LINUX_GPU" => Some("Video"),
        "LARP_PRELOAD_THREADS" | "LARP_PIPELINE_HOLD_PRIORITY" | "LARP_PIPELINE_BLOBS" => {
            Some("Graphics cache")
        }
        _ => None,
    }
}

impl App {
    /// What the game gets when the launcher leaves the variable alone.
    fn without_launcher(&self, var: &str) -> Option<(String, env::Source)> {
        env::effective(var, &Vars::new(), &self.linux_env, &self.data_home)
    }

    /// The value LL sets for `var`, if it does: a launch option or a custom one.
    fn set_here(&self, var: &str) -> Option<&String> {
        let entry = self.config.entry();
        entry.launch.get(var).or_else(|| entry.custom.get(var))
    }

    /// The row's text: what LL sets, else what the game gets without LL and
    /// who sets it.
    fn value_text(chosen: Option<&String>, fallback: &Option<(String, env::Source)>) -> String {
        match (chosen, fallback) {
            (Some(value), _) => shown(value),
            (None, Some((value, _))) => shown(value),
            (None, None) => "Default".to_owned(),
        }
    }

    fn option_value_text(
        option: &LaunchOption,
        chosen: Option<&String>,
        fallback: &Option<(String, env::Source)>,
    ) -> String {
        let value = chosen
            .map(String::as_str)
            .or_else(|| fallback.as_ref().map(|(value, _)| value.as_str()));
        value.map_or_else(|| "Default".to_owned(), |value| option_value_label(option, value))
    }

    /// The row's side note: what the launcher passes by default.
    fn source_note(fallback: &Option<(String, env::Source)>) -> String {
        match fallback {
            Some((value, _)) => format!("Default: {}.", shown(value)),
            None => "Default: Game decides.".to_owned(),
        }
    }

    fn option_source_note(option: &LaunchOption, fallback: &Option<(String, env::Source)>) -> String {
        match fallback {
            Some((value, _)) => format!("Default: {}.", option_value_label(option, value)),
            None => "Default: Game decides.".to_owned(),
        }
    }

    fn launch_option_row(&self, n: usize, option: &LaunchOption) -> MenuRow {
        let chosen = self.set_here(option.env);
        let fallback = self.without_launcher(option.env);
        let text = Self::option_value_text(option, chosen, &fallback);
        let (action, control) = if option.values.is_empty() {
            (
                Action::Var(option.env.to_owned()),
                Control::Button {
                    value: text,
                    action: "EDIT".to_owned(),
                },
            )
        } else if is_amount(option) {
            let values: Vec<String> = option
                .values
                .iter()
                .map(|value| (*value).to_owned())
                .collect();
            let axis = slider_axis(&values);
            let effective = chosen
                .cloned()
                .or_else(|| fallback.as_ref().map(|(value, _)| value.clone()));
            let index = slider_index(&axis, effective.as_deref());
            let empty = index.is_some_and(|i| empty_slider_value(&axis[i]));
            (
                Action::Launch(n),
                Control::Slider {
                    index,
                    len: axis.len(),
                    empty,
                    text,
                },
            )
        } else {
            (Action::Launch(n), Control::Pick(text))
        };
        MenuRow {
            action,
            label: option.label.to_owned(),
            control,
            about: option.about.to_owned(),
            warning: None,
            flag: false,
            footnote: format!(
                "{}\nApplies on next launch.\nVariable: {}",
                Self::option_source_note(option, &fallback),
                option.env
            ),
            can_reset: self.set_here(option.env).is_some(),
            group: None,
        }
    }

    pub(super) fn video_option_rows(&self) -> Vec<MenuRow> {
        let entry = self.config.entry();
        let generation = env::effective(
            "LARP_FRAME_GENERATION",
            &entry.launch,
            &self.linux_env,
            &self.data_home,
        );
        let hidden = generation.as_ref().map(|(value, _)| value.as_str());
        LAUNCH_OPTIONS
            .iter()
            .enumerate()
            .filter_map(|(n, option)| {
                let group = video_option_group(option.env)?;
                if self.settings.has_env(option.env) || is_hidden(option.env, hidden) {
                    return None;
                }
                let mut row = self.launch_option_row(n, option);
                row.group = (group != "Video").then(|| group.to_owned());
                Some(row)
            })
            .collect()
    }

    pub(super) fn option_rows(&self) -> Vec<MenuRow> {
        let entry = self.config.entry();
        let toggle = |action, label: &str, off: bool, about: &str, footnote: String| MenuRow {
            action,
            label: label.to_owned(),
            control: Control::Pick(if off { "off" } else { "on" }.to_owned()),
            about: about.to_owned(),
            warning: None,
            flag: false,
            footnote,
            can_reset: off,
            group: None,
        };
        let mut gamemode = toggle(
            Action::GameMode,
            "GameMode",
            entry.no_gamemode,
            "Runs the game under Feral GameMode (gamemoderun), which asks the system for its performance settings while the game runs.",
            "Applies on next launch.".to_owned(),
        );
        if !game::on_path("gamemoderun") {
            gamemode.control = Control::Info("not installed".to_owned());
            gamemode.warning = Some("gamemoderun was not found. Install GameMode (the gamemode package) and this switch works.".to_owned());
            gamemode.flag = true;
        }
        let crash = toggle(
            Action::CrashLog,
            "Save crash log",
            entry.no_crash_log,
            "Keeps what the game process writes to stderr (Wine and vkd3d-proton report a GPU hang there) in LARP's data folder as stderr-<build folder>.log. The previous run's log is kept as .1. A build script that keeps its own stderr leaves this one nearly empty.",
            "Applies on next launch.".to_owned(),
        );
        let mut rows = vec![gamemode, crash];
        let generation = env::effective(
            "LARP_FRAME_GENERATION",
            &entry.launch,
            &self.linux_env,
            &self.data_home,
        );
        let hidden = generation.as_ref().map(|(value, _)| value.as_str());
        rows.extend(
            LAUNCH_OPTIONS
                .iter()
                .enumerate()
                .filter(|(_, o)| {
                    !is_hidden(o.env, hidden)
                        && !self.settings.has_env(o.env)
                        && video_option_group(o.env).is_none()
                })
                .map(|(n, option)| self.launch_option_row(n, option)),
        );
        // Environment variables that have no row of their own
        rows.extend(env::extra_names(&self.linux_env).into_iter().filter(|name| !self.settings.has_env(name)).map(|name| {
            let fallback = self.without_launcher(name);
            MenuRow {
                action: Action::Var(name.to_owned()),
                label: name.to_owned(),
                control: Control::Button {
                    value: Self::value_text(self.set_here(name), &fallback),
                    action: "EDIT".to_owned(),
                },
                about: "A saved launch option. Change it here and the launcher passes your value to the game.".to_owned(),
                warning: None,
                flag: false,
                footnote: format!("{}\nApplies on next launch.", Self::source_note(&fallback)),
                can_reset: self.set_here(name).is_some(),
                group: None,
            }
        }));
        let custom = &entry.custom;
        let list: Vec<String> = custom.iter().map(|(k, v)| format!("{k}={v}")).collect();
        rows.push(MenuRow {
            action: Action::Custom,
            label: "Set Custom Launch Options".to_owned(),
            control: Control::Button {
                value: if custom.is_empty() { "none set".to_owned() } else { format!("{} set", custom.len()) },
                action: "EDIT".to_owned(),
            },
            about: "Any other environment variables for the game: add, change or remove NAME=VALUE pairs. They are passed on top of the options above.".to_owned(),
            warning: None,
            flag: false,
            footnote: format!("Applies on next launch.\n{}", list.join("\n")),
            can_reset: false,
            group: None,
        });
        rows
    }

    /// Opens the editor for the text value of `var`.
    pub(super) fn edit_var(&mut self, var: &str) {
        let value = self
            .set_here(var)
            .cloned()
            .or_else(|| self.without_launcher(var).map(|(v, _)| v))
            .unwrap_or_default();
        self.custom = Some(Editor {
            only: Some(var.to_owned()),
            value,
            ..Editor::default()
        });
    }

    pub(super) fn toggle_wrapper(&mut self, crash_log: bool) {
        let entry = self.config.entry_mut();
        let flag = if crash_log {
            &mut entry.no_crash_log
        } else {
            &mut entry.no_gamemode
        };
        *flag = !*flag;
        self.save_config();
    }

    pub(super) fn reset_wrapper(&mut self, crash_log: bool) {
        let entry = self.config.entry_mut();
        let flag = if crash_log {
            &mut entry.no_crash_log
        } else {
            &mut entry.no_gamemode
        };
        *flag = false;
        self.save_config();
    }

    pub(super) fn change_option(&mut self, n: usize, event: Event) {
        let option = &LAUNCH_OPTIONS[n];
        if matches!(event, Event::Reset) {
            let entry = self.config.entry_mut();
            reset_override(&mut entry.launch, &mut entry.custom, option.env);
            self.save_config();
            return;
        }
        if is_amount(option) {
            let values: Vec<String> = option
                .values
                .iter()
                .map(|value| (*value).to_owned())
                .collect();
            let axis = slider_axis(&values);
            let effective = self
                .set_here(option.env)
                .cloned()
                .or_else(|| self.without_launcher(option.env).map(|(value, _)| value));
            let now = slider_index(&axis, effective.as_deref());
            let next = match event {
                Event::Set(i) => i.min(axis.len() - 1),
                Event::Step(by) => step_effective(&axis, now, by),
                Event::Activate => step_effective(&axis, now, 1),
                Event::Reset => unreachable!(),
            };
            let entry = self.config.entry_mut();
            entry.custom.remove(option.env);
            entry
                .launch
                .insert(option.env.to_owned(), axis[next].clone());
            self.save_config();
            return;
        }
        let len = option.values.len() as i32 + 1;
        let now = self
            .config
            .entry()
            .launch
            .get(option.env)
            .or_else(|| self.config.entry().custom.get(option.env))
            .and_then(|v| option.values.iter().position(|c| c == v))
            .map_or(0, |i| i as i32 + 1);
        let next = match event {
            Event::Set(i) => (i as i32).clamp(0, len - 1),
            Event::Step(by) => (now + by).rem_euclid(len),
            Event::Activate => (now + 1) % len,
            Event::Reset => unreachable!(),
        };
        if next == now {
            return;
        }
        let entry = self.config.entry_mut();
        entry.custom.remove(option.env);
        match next {
            0 => entry.launch.remove(option.env),
            i => entry.launch.insert(
                option.env.to_owned(),
                option.values[i as usize - 1].to_owned(),
            ),
        };
        self.save_config();
    }
}

/// The custom options editor's own state: the entry being added.
#[derive(Default)]
pub(super) struct Editor {
    /// Editing this one variable's value rather than the custom list.
    only: Option<String>,
    name: String,
    value: String,
    error: String,
    /// The name field has been given the focus once.
    asked: bool,
}

impl App {
    /// The editor for `custom` options, over the page; Esc or a click outside closes it.
    pub(super) fn custom_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.custom.take() else {
            return;
        };
        let (mut changed, mut done) = (false, false);
        let entry = self.config.entry_mut();
        let (custom, launch) = (&mut entry.custom, &mut entry.launch);
        let frame = Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 245))
            .corner_radius(4)
            .inner_margin(Margin::same(20));
        let modal = egui::Modal::new("custom-options".into()).frame(frame).show(ctx, |ui| {
            ui.set_width(620.0);
            if let Some(name) = editor.only.clone() {
                let option = LAUNCH_OPTIONS.iter().find(|o| o.env == name);
                ui.label(RichText::new(name.to_uppercase()).font(style::head(30.0)));
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::PINK);
                ui.add_space(8.0);
                let field = ui.add(TextEdit::singleline(&mut editor.value).desired_width(580.0));
                if !std::mem::replace(&mut editor.asked, true) {
                    field.request_focus();
                }
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.add_space(8.0);
                let button = |ui: &mut egui::Ui, text: &str| {
                    ui.button(RichText::new(text).font(style::head(20.0))).clicked()
                };
                ui.horizontal(|ui| {
                    if button(ui, "SET") || enter {
                        let ok = match option {
                            Some(o) => env::check_value(o, &editor.value)
                                .then_some(())
                                .ok_or_else(|| "That is not a value this variable takes.".to_owned()),
                            None => env::check_custom(&name, &editor.value),
                        };
                        match ok {
                            Ok(()) => {
                                let map = if option.is_some() { &mut *launch } else { &mut *custom };
                                map.insert(name.clone(), editor.value.clone());
                                (changed, done) = (true, true);
                            }
                            Err(error) => editor.error = error,
                        }
                    }
                    if button(ui, "RESET") {
                        launch.remove(&name);
                        custom.remove(&name);
                        (changed, done) = (true, true);
                    }
                    done |= button(ui, "CANCEL");
                });
                if !editor.error.is_empty() {
                    ui.label(RichText::new(&editor.error).color(style::WARN));
                }
                return;
            }
            ui.label(RichText::new("CUSTOM LAUNCH OPTIONS").font(style::head(30.0)));
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, style::PINK);
            ui.add_space(8.0);
            ui.label(
                RichText::new("Environment variables for the game, on top of the options above. Applies on next launch.")
                    .size(13.0)
                    .color(style::DIM),
            );
            ui.add_space(10.0);
            let button = |ui: &mut egui::Ui, text: &str| {
                ui.button(RichText::new(text).font(style::head(20.0))).clicked()
            };
            let mut remove = None;
            for (name, value) in custom.iter_mut() {
                ui.horizontal(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(210.0, 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| ui.add(egui::Label::new(RichText::new(name.as_str()).monospace().size(14.0)).truncate()),
                    );
                    ui.label("=");
                    changed |= ui.add(TextEdit::singleline(value).desired_width(250.0)).changed();
                    if button(ui, "REMOVE") {
                        remove = Some(name.clone());
                    }
                });
            }
            if custom.is_empty() {
                ui.label(RichText::new("Nothing set yet.").color(style::DIM));
            }
            if let Some(name) = remove {
                custom.remove(&name);
                changed = true;
            }
            ui.add_space(12.0);
            ui.label(RichText::new("ADD").font(style::head(22.0)).color(style::PINK));
            let mut add = false;
            ui.horizontal(|ui| {
                let name = ui.add(TextEdit::singleline(&mut editor.name).hint_text("NAME").desired_width(210.0));
                if !std::mem::replace(&mut editor.asked, true) {
                    name.request_focus();
                }
                ui.label("=");
                let value = ui.add(TextEdit::singleline(&mut editor.value).hint_text("value").desired_width(250.0));
                let enter = (name.lost_focus() || value.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                add = button(ui, "ADD") || enter;
            });
            if add {
                let name = editor.name.trim().to_owned();
                editor.error = match env::check_custom(&name, &editor.value) {
                    Err(error) => error,
                    Ok(()) if custom.contains_key(&name) => format!("{name} is set above: change its value there."),
                    Ok(()) => {
                        custom.insert(name, std::mem::take(&mut editor.value));
                        editor.name.clear();
                        changed = true;
                        String::new()
                    }
                };
            }
            if !editor.error.is_empty() {
                ui.label(RichText::new(&editor.error).color(style::WARN));
            }
            ui.add_space(12.0);
            done = button(ui, "DONE");
        });
        if changed {
            self.save_config();
        }
        if !(done || modal.should_close()) {
            self.custom = Some(editor);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        empty_slider_value, is_amount, is_hidden, option_value_label, reset_override, slider_axis,
        slider_index, slider_number, step_axis, step_effective, video_option_group,
    };
    use launcher::runtime::larp::env::LAUNCH_OPTIONS;
    use launcher::runtime::Vars;

    #[test]
    fn every_launch_slider_has_one_monotonic_position_per_value() {
        use launcher::runtime::larp::env::LAUNCH_OPTIONS;

        for option in LAUNCH_OPTIONS.iter().filter(|option| is_amount(option)) {
            let axis = slider_axis(
                &option
                    .values
                    .iter()
                    .map(|v| (*v).to_owned())
                    .collect::<Vec<_>>(),
            );
            assert!(
                axis.windows(2)
                    .all(|pair| slider_number(&pair[0]) < slider_number(&pair[1]))
            );
            assert_eq!(axis.len(), option.values.len());
        }
    }

    #[test]
    fn an_unset_frame_cap_uses_its_effective_value_and_steps_to_neighbors() {
        use launcher::runtime::larp::env::LAUNCH_OPTIONS;

        let option = LAUNCH_OPTIONS
            .iter()
            .find(|option| option.env == "LARP_FRAME_RATE")
            .unwrap();
        let axis = slider_axis(
            &option
                .values
                .iter()
                .map(|v| (*v).to_owned())
                .collect::<Vec<_>>(),
        );
        let auto_index = slider_index(&axis, Some("60")).unwrap();
        assert_eq!(axis[auto_index], "60");
        assert_eq!(axis[step_axis(&axis, auto_index, 1)], "120");
        assert_eq!(axis[step_axis(&axis, auto_index, -1)], "40");
        assert_eq!(axis[step_effective(&axis, None, -1)], "60");
        assert_eq!(axis[step_effective(&axis, None, 1)], "60");
    }

    #[test]
    fn off_is_empty_but_a_thirty_fps_cap_is_not() {
        assert!(empty_slider_value("off"));
        assert!(!empty_slider_value("30"));
    }

    #[test]
    fn reset_removes_launcher_and_custom_values() {
        let mut launch = Vars::from([("LARP_FRAME_RATE".to_owned(), "120".to_owned())]);
        let mut custom = Vars::from([("LARP_FRAME_RATE".to_owned(), "240".to_owned())]);
        reset_override(&mut launch, &mut custom, "LARP_FRAME_RATE");
        assert!(!launch.contains_key("LARP_FRAME_RATE"));
        assert!(!custom.contains_key("LARP_FRAME_RATE"));
    }

    #[test]
    fn boolean_values_and_error_levels_use_plain_labels() {
        let binary = LAUNCH_OPTIONS
            .iter()
            .find(|option| option.env == "PROTON_ENABLE_NVAPI")
            .unwrap();
        assert_eq!(option_value_label(binary, "1"), "Yes");
        assert_eq!(option_value_label(binary, "0"), "No");
        assert_eq!(binary.values, ["0", "1"]);

        let debug = LAUNCH_OPTIONS
            .iter()
            .find(|option| option.env == "VKD3D_DEBUG")
            .unwrap();
        assert_eq!(option_value_label(debug, "err"), "Error");

        let texture = LAUNCH_OPTIONS
            .iter()
            .find(|option| option.env == "LARP_TEXTURE_DETAIL")
            .unwrap();
        assert_eq!(option_value_label(texture, "1"), "1");
    }

    #[test]
    fn visual_launch_options_belong_to_video_or_graphics_cache() {
        assert_eq!(video_option_group("LARP_DLSS_PRESET"), Some("Video"));
        assert_eq!(video_option_group("LARP_DISPLAY_MODE"), Some("Video"));
        assert_eq!(video_option_group("LARP_PIPELINE_BLOBS"), Some("Graphics cache"));
        assert_eq!(video_option_group("PROTON_ENABLE_NVAPI"), None);
    }

    #[test]
    fn the_generator_row_shows_only_while_frame_generation_is_on() {
        assert!(is_hidden("LARP_FRAME_GENERATOR", Some("off")));
        assert!(!is_hidden("LARP_FRAME_GENERATOR", Some("2x")));
        assert!(!is_hidden("LARP_FRAME_GENERATOR", None));
        assert!(!is_hidden("LARP_REFLEX", Some("off")));
    }
}
