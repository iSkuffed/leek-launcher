//! Launch Options: environment variables set on the game's process. They are
//! kept in the launcher's config; `linux.env` is never written.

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

/// Whether a launch option's row is left out: the frame generator means
/// nothing while frame generation is off.
fn is_hidden(var: &str, generation: Option<&str>) -> bool {
    var == "LARP_FRAME_GENERATOR" && generation.is_some_and(|g| g.eq_ignore_ascii_case("off"))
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
            (None, Some((value, source))) => shown(&format!("{value} ({})", source.tag())),
            (None, None) => "Auto".to_owned(),
        }
    }

    /// The row's side note: where the value comes from and how to get back to linux.env's.
    fn source_note(&self, var: &str, fallback: &Option<(String, env::Source)>) -> String {
        let file = self.linux_env.get(var).filter(|v| !v.is_empty());
        match (self.set_here(var), fallback, file) {
            (Some(_), _, Some(file)) => format!("Set in Leek Launcher. linux.env has {file}; reset to get that back."),
            (Some(_), Some((value, source)), None) => format!("Set in Leek Launcher. Without it: {value}, from {}.", source.name()),
            (Some(_), None, None) => "Set in Leek Launcher. Nothing else sets it.".to_owned(),
            (None, Some((value, source)), _) => format!("Now: {value}, from {}.", source.name()),
            (None, None, _) => "Nothing sets it, so LARP and your game settings decide.".to_owned(),
        }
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
        let generation = env::effective("LARP_FRAME_GENERATION", &entry.launch, &self.linux_env, &self.data_home);
        let hidden = generation.as_ref().map(|(value, _)| value.as_str());
        rows.extend(LAUNCH_OPTIONS.iter().enumerate().filter(|(_, o)| !is_hidden(o.env, hidden)).map(|(n, option)| {
            let chosen = entry.launch.get(option.env);
            let fallback = self.without_launcher(option.env);
            let text = Self::value_text(chosen, &fallback);
            let (action, control) = if option.values.is_empty() {
                (
                    Action::Var(option.env.to_owned()),
                    Control::Button { value: text, action: "EDIT".to_owned() },
                )
            } else if is_amount(option) {
                // step 0 is "auto"; an "off" after it is empty too
                let empty = 1 + usize::from(style::is_neutral(option.values[0]));
                // unset here: the bar shows what linux.env gives the game
                let at = |v: &String| option.values.iter().position(|c| c == v).map(|i| i + 1);
                let index = match chosen {
                    None => Some(fallback.as_ref().and_then(|(v, _)| at(v)).unwrap_or(0)),
                    Some(v) => at(v),
                };
                (
                    Action::Launch(n),
                    Control::Slider { index, len: option.values.len() + 1, empty, text },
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
                    self.source_note(option.env, &fallback),
                    option.env
                ),
            }
        }));
        // what linux.env sets that has no row of its own
        rows.extend(env::extra_names(&self.linux_env).into_iter().map(|name| {
            let fallback = self.without_launcher(name);
            MenuRow {
                action: Action::Var(name.to_owned()),
                label: name.to_owned(),
                control: Control::Button {
                    value: Self::value_text(self.set_here(name), &fallback),
                    action: "EDIT".to_owned(),
                },
                about: "Set by your linux.env. Change it here and the launcher passes your value on top of it; linux.env is not edited.".to_owned(),
                warning: None,
                flag: false,
                footnote: format!("{}\nApplies on next launch.", self.source_note(name, &fallback)),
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
            about: "Any other environment variables for the game: add, change or remove NAME=VALUE pairs. They are passed on top of the options above, and win over linux.env, which the launcher never edits.".to_owned(),
            warning: None,
            flag: false,
            footnote: format!("Applies on next launch.\n{}", list.join("\n")),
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
        self.custom = Some(Editor { only: Some(var.to_owned()), value, ..Editor::default() });
    }

    pub(super) fn toggle_wrapper(&mut self, crash_log: bool) {
        let entry = self.config.entry_mut();
        let flag = if crash_log { &mut entry.no_crash_log } else { &mut entry.no_gamemode };
        *flag = !*flag;
        self.save_config();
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
                    if button(ui, "RESET TO LINUX.ENV") {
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
                RichText::new("Environment variables for the game, on top of the options above. They win over linux.env. Applies on next launch.")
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
    use super::is_hidden;

    #[test]
    fn the_generator_row_shows_only_while_frame_generation_is_on() {
        assert!(is_hidden("LARP_FRAME_GENERATOR", Some("off")));
        assert!(!is_hidden("LARP_FRAME_GENERATOR", Some("2x")));
        assert!(!is_hidden("LARP_FRAME_GENERATOR", None));
        assert!(!is_hidden("LARP_REFLEX", Some("off")));
    }
}
