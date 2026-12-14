//! Launch Options: environment variables set on the game's process. They are
//! kept in the launcher's config; `linux.env` is never written.

use super::{Action, App, MenuRow};
use crate::style::{self, Control, Event, shown};
use eframe::egui::{self, Color32, Frame, Key, Margin, RichText, TextEdit, vec2};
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
        let mut rows: Vec<MenuRow> = LAUNCH_OPTIONS
            .iter()
            .enumerate()
            .map(|(n, option)| {
                let chosen = self.config.entry().launch.get(option.env);
                let fallback = self.without_launcher(option.env);
                let text = match (chosen, &fallback) {
                    (Some(value), _) => shown(value),
                    (None, Some((value, _))) => shown(&format!("auto ({value})")),
                    (None, None) => "Auto".to_owned(),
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
            .collect();
        let custom = &self.config.entry().custom;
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
        let custom = &mut self.config.entry_mut().custom;
        let frame = Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 245))
            .corner_radius(4)
            .inner_margin(Margin::same(20));
        let modal = egui::Modal::new("custom-options".into()).frame(frame).show(ctx, |ui| {
            ui.set_width(620.0);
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
