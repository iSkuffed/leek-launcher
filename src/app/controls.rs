//! Controls: which keys and mouse buttons press which controller button, and
//! the mouse and driving options. LARP reads the file when the game starts.

use super::{Action, App, MenuRow, chrome, pad::Nav};
use crate::style::{self, Control, Event};
use eframe::egui::{self, Align, Key, Layout, PointerButton, RichText};
use launcher::runtime::{
    Runtime,
    Vars,
    vodka_controls as vodka,
    larp::{
        controls::{self, BINDINGS, Doc, Edit, GROUPS, Opt, Profile},
        env, ini,
    },
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// What a row on this page changes.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Row {
    Profile,
    Option(Opt),
    /// An index into `BINDINGS`.
    Binding(usize),
    /// Vodka's: a choice on the General tab.
    VodkaOption(vodka::Opt),
    /// Vodka's: an index into its own `BINDINGS`.
    VodkaBinding(usize),
}

/// A row waiting for a key.
struct Capture {
    binding: usize,
    /// `binding` is an index into Vodka's table.
    vodka: bool,
    /// The key joins the ones there instead of replacing them.
    add: bool,
    /// A modifier held down: the key itself, if let go with nothing else.
    held: Option<u8>,
    /// No modifier has been down since the row started listening.
    armed: bool,
}

#[derive(Default)]
pub(super) struct Controls {
    path: PathBuf,
    bytes: Vec<u8>,
    doc: Doc,
    problem: Option<String>,
    looked: Option<Instant>,
    focused: bool,
    /// A preset chosen over the player's own keys, waiting for a yes.
    pending: Option<Profile>,
    capture: Option<Capture>,
}

/// Sensitivity in hundredths: the slider's ends, and its step.
const SENS_MIN: i32 = 5;
const SENS_MAX: i32 = 500;
/// The most LARP takes, for a file that already goes past the slider.
const SENS_LIMIT: i32 = 1000;
const SENS_STEP: i32 = 5;

const CENTERING: [(&str, &str); 3] = [("1", "Always"), ("auto", "After a pause"), ("0", "Never")];

fn option_text(option: Opt) -> (&'static str, &'static str) {
    match option {
        Opt::Sensitivity => (
            "Mouse sensitivity",
            "How far the camera turns when you move the mouse.",
        ),
        Opt::InvertY => (
            "Invert look up / down",
            "Move the mouse forward to look down.",
        ),
        Opt::WheelInvert => (
            "Invert mouse wheel",
            "Turns the mouse wheel's direction around.",
        ),
        Opt::AutoCenter => (
            "Camera auto-center",
            "Whether the camera swings back behind your vehicle.\n\nAfter a pause: it stays where you put it while you use the mouse, then returns.",
        ),
        Opt::KeyboardDriving => (
            "Keyboard driving",
            "Drive with the move keys: forward and back are gas and brake, left and right steer. The keys on the Driving tab work only with this on.",
        ),
    }
}

fn option_shown(option: Opt, value: &str) -> String {
    match option {
        Opt::Sensitivity => value.to_owned(),
        Opt::AutoCenter => CENTERING
            .iter()
            .find(|(v, _)| *v == value)
            .map_or(value, |(_, shown)| *shown)
            .to_owned(),
        _ if value == "1" => "Yes".to_owned(),
        _ => "No".to_owned(),
    }
}

fn hundredths(value: &str) -> i32 {
    value
        .parse::<f32>()
        .map_or(100, |v| (v * 100.0).round() as i32)
}

/// The next step of the slider in the direction of `by`.
fn sens_step(now: i32, by: i32) -> i32 {
    let next = if by > 0 {
        (now / SENS_STEP + 1) * SENS_STEP
    } else {
        ((now + SENS_STEP - 1) / SENS_STEP - 1) * SENS_STEP
    };
    next.clamp(SENS_MIN, SENS_LIMIT)
}

fn key_list(keys: &[u8]) -> String {
    if keys.is_empty() {
        return "None".to_owned();
    }
    let names: Vec<String> = keys.iter().map(|&vk| controls::key_label(vk)).collect();
    names.join(", ")
}

/// The key LARP knows a key press as. Letters follow the keyboard layout,
/// everything else the place of the key.
fn vk_of(key: Key, physical: Option<Key>) -> Option<u8> {
    let letter = key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_alphabetic();
    let key = if letter { key } else { physical.unwrap_or(key) };
    controls::parse_vk(match key {
        Key::OpenBracket => "LBracket",
        Key::CloseBracket => "RBracket",
        Key::Backtick => "Grave",
        other => other.name(),
    })
}

fn mouse_vk(button: PointerButton) -> u8 {
    match button {
        PointerButton::Primary => 0x01,
        PointerButton::Secondary => 0x02,
        PointerButton::Middle => 0x04,
        PointerButton::Extra1 => 0x05,
        PointerButton::Extra2 => 0x06,
    }
}

impl Controls {
    pub(super) fn tabs(&self) -> Vec<String> {
        if self.problem.is_some() {
            return Vec::new();
        }
        std::iter::once("General")
            .chain(GROUPS)
            .map(str::to_owned)
            .collect()
    }

    pub(super) fn capturing(&self) -> bool {
        self.capture.is_some()
    }
}

impl App {
    /// The variables the game gets from Launch Options.
    fn control_vars(&self) -> Vars {
        let entry = self.config.entry();
        let mut vars = entry.custom.clone();
        vars.extend(entry.launch.clone());
        vars
    }

    fn control_env(&self) -> impl Fn(&str) -> Option<String> + use<> {
        let vars = self.control_vars();
        let (linux_env, data_home) = (self.linux_env.clone(), self.data_home.clone());
        let runtime = self.config.runtime;
        move |var| {
            env::effective(var, &vars, &linux_env, &data_home, runtime).map(|(value, _)| value)
        }
    }

    /// Reads the file anew: the game's own menu writes it too.
    pub(super) fn read_controls(&mut self) {
        let env = self.control_env();
        let state = &mut self.controls;
        state.looked = Some(Instant::now());
        if self.config.runtime == Runtime::Vodka {
            let dir = self.config.entry().dir.as_deref();
            let Some(dir) = dir.filter(|d| Runtime::Vodka.is_dir(d)) else {
                state.problem = Some("Set up Vodka on the Install page first.".to_owned());
                return;
            };
            state.path = dir.join("bindings.ini");
            (state.bytes, state.problem) = match std::fs::read(&state.path) {
                Ok(bytes) => (bytes, None),
                // Vodka writes it the first time it runs
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => (Vec::new(), None),
                Err(error) => (Vec::new(), Some(format!("Your controls could not be read: {error}"))),
            };
            return;
        }
        let Some(build) = self.config.entry().dir.as_ref() else {
            state.problem = Some("Set up LARP on the Install page first.".to_owned());
            return;
        };
        state.path = controls::locate(build, &self.data_home, env("LARP_CONTROLS_INI").as_deref());
        let read = match std::fs::read(&state.path) {
            Ok(bytes) if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) => {
                Err("Your controls are saved in a form Leek Launcher cannot change. Change them in the game's F10 menu.".to_owned())
            }
            Ok(bytes) => Ok(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(format!("Your controls could not be read: {error}")),
        };
        (state.bytes, state.problem) = match read {
            Ok(bytes) => (bytes, None),
            Err(problem) => (Vec::new(), Some(problem)),
        };
        state.doc = Doc::read(&state.bytes);
    }

    /// Every frame: rereads once a second and on coming back to the window,
    /// and drops what was half done when the focus moved on.
    pub(super) fn watch_controls(&mut self, ctx: &egui::Context) {
        let focused = ctx.input(|i| i.focused);
        let had = std::mem::replace(&mut self.controls.focused, focused);
        let regained = focused && !had;
        if self.page != super::Page::Controls {
            self.controls.pending = None;
            self.controls.capture = None;
            return;
        }
        if self.side.is_some() || self.tab != 0 || self.selected != 0 {
            self.controls.pending = None;
        }
        if regained
            || self
                .controls
                .looked
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            self.read_controls();
        }
    }

    pub(super) fn control_rows(&self) -> Vec<MenuRow> {
        if let Some(problem) = &self.controls.problem {
            return vec![MenuRow {
                group: None,
                action: Action::Controls(Row::Profile),
                label: "Controls".to_owned(),
                control: Control::Info("Unavailable".to_owned()),
                about: problem.clone(),
                warning: None,
                flag: false,
                footnote: String::new(),
                can_reset: false,
                lock: None,
            }];
        }
        let running = self.game_running().then(|| {
            "The game is running. Changing anything in its F10 menu now undoes changes made here."
                .to_owned()
        });
        if self.config.runtime == Runtime::Vodka {
            return self.vodka_control_rows(running);
        }
        let env = self.control_env();
        let doc = &self.controls.doc;
        let footnote = |default: String| format!("Reset Value: {default}\nApplies on next launch.");
        let option_row = |option: Opt| {
            let (label, about) = option_text(option);
            let value = doc.value(option, &env);
            let default = doc.default_value(option, &env);
            let text = option_shown(option, &value);
            let control = if option == Opt::Sensitivity {
                let now = hundredths(&value);
                let max = if now > SENS_MAX { SENS_LIMIT } else { SENS_MAX };
                Control::Slider {
                    index: Some((now.clamp(SENS_MIN, max) - SENS_MIN) as usize),
                    len: (max - SENS_MIN + 1) as usize,
                    zero: None,
                    text,
                }
            } else {
                Control::Pick(text)
            };
            MenuRow {
                group: Some(
                    match option {
                        Opt::Sensitivity | Opt::WheelInvert => "Mouse",
                        Opt::InvertY | Opt::AutoCenter => "Camera",
                        Opt::KeyboardDriving => "Driving",
                    }
                    .to_owned(),
                ),
                action: Action::Controls(Row::Option(option)),
                label: label.to_owned(),
                control,
                about: about.to_owned(),
                warning: running.clone(),
                flag: false,
                footnote: footnote(option_shown(option, &default)),
                can_reset: true,
                lock: None,
            }
        };
        if self.tab == 0 {
            let profile = self.controls.pending.unwrap_or(doc.profile);
            let pending = self.controls.pending.map(|p| {
                format!(
                    "{} replaces the keys you set yourself. Select it to do that, or move away to keep them.",
                    p.label()
                )
            });
            let warnings: Vec<String> = pending.iter().chain(&running).cloned().collect();
            let mut rows = vec![MenuRow {
                group: Some("Profile".to_owned()),
                action: Action::Controls(Row::Profile),
                label: "Profile".to_owned(),
                control: Control::Pick(profile.label().to_owned()),
                about: "Which set of keys you play with.\n\nClassic: keys like earlier PC games, with keyboard driving.\nModern: a newer PC layout.\nCustom: your own keys. Changing any key switches to it.".to_owned(),
                warning: (!warnings.is_empty()).then(|| warnings.join("\n\n")),
                flag: pending.is_some(),
                footnote: footnote(Profile::Classic.label().to_owned()),
                can_reset: true,
                lock: None,
            }];
            rows.extend(
                [
                    Opt::Sensitivity,
                    Opt::WheelInvert,
                    Opt::InvertY,
                    Opt::AutoCenter,
                    Opt::KeyboardDriving,
                ]
                .map(option_row),
            );
            return rows;
        }
        let keys: Vec<Vec<u8>> = BINDINGS.iter().map(|b| doc.keys(b, &env)).collect();
        BINDINGS
            .iter()
            .enumerate()
            .filter(|(_, b)| b.group + 1 == self.tab)
            .map(|(n, binding)| {
                let shared = controls::sharing(&keys, n);
                let mut warnings: Vec<String> = shared
                    .iter()
                    .map(|&(other, vk)| {
                        let other = &BINDINGS[other];
                        format!(
                            "{} is also used by {} ({} tab).",
                            controls::key_label(vk),
                            other.label,
                            GROUPS[other.group]
                        )
                    })
                    .collect();
                if let Some((vk, direction)) = controls::fixed_use(n, &keys[n]) {
                    warnings.push(format!(
                        "Key {} always presses {direction} as well.",
                        controls::key_label(vk)
                    ));
                }
                let flag = !warnings.is_empty();
                warnings.extend(running.clone());
                let default = doc.default_keys(binding, &env);
                let listening = self.controls.capture.as_ref().filter(|c| c.binding == n);
                let replacing = listening.is_some_and(|c| !c.add);
                MenuRow {
                    group: Some(GROUPS[binding.group].to_owned()),
                    action: Action::Controls(Row::Binding(n)),
                    label: binding.label.to_owned(),
                    control: Control::Keys {
                        keys: if replacing {
                            Vec::new()
                        } else {
                            keys[n].clone()
                        },
                        shared: shared.iter().map(|&(_, vk)| vk).collect(),
                        listening: listening.is_some(),
                        add: !binding.single && !keys[n].is_empty() && listening.is_none(),
                    },
                    about: binding.about.to_owned(),
                    warning: (!warnings.is_empty()).then(|| warnings.join("\n\n")),
                    flag,
                    footnote: footnote(key_list(&default)),
                    can_reset: true,
                    lock: None,
                }
            })
            .collect()
    }

    /// Makes `edit` in the file as it is now, and writes it if that changed.
    /// The row shows the result, so only a failure has a message.
    #[track_caller]
    fn edit_controls(&mut self, edit: &Edit<'_>) {
        self.read_controls();
        if self.controls.problem.is_some() {
            return;
        }
        let new = controls::apply(&self.controls.bytes, edit, &self.control_env());
        if new == self.controls.bytes {
            return;
        }
        self.log_file_change("controls file", &self.controls.bytes, &new);
        match ini::save(&self.controls.path, &new) {
            Ok(()) => self.message.clear(),
            Err(error) => self.message = format!("Not saved: {error:#}"),
        }
        self.read_controls();
    }

    pub(super) fn change_control(&mut self, row: Row, event: Event) {
        if self.controls.problem.is_some() {
            return;
        }
        match row {
            Row::Profile => self.change_profile(event),
            Row::Option(option) => self.change_control_option(option, event),
            Row::VodkaOption(option) => self.change_vodka_option(option, event),
            Row::VodkaBinding(n) => {
                let binding = &vodka::BINDINGS[n];
                let has_key = !vodka::keys(&self.controls.bytes, binding).is_empty();
                let add = match event {
                    Event::Reset => {
                        let keys = vodka::default_keys(binding);
                        return self.edit_vodka(|bytes| vodka::set_keys(bytes, binding, &keys));
                    }
                    Event::Activate => false,
                    Event::Step(1) => has_key,
                    _ => return,
                };
                self.controls.capture =
                    Some(Capture { binding: n, vodka: true, add, held: None, armed: false });
            }
            Row::Binding(n) => {
                let binding = &BINDINGS[n];
                let has_key = !self
                    .controls
                    .doc
                    .keys(binding, &self.control_env())
                    .is_empty();
                let add = match event {
                    Event::Reset => {
                        return self.edit_controls(&Edit::Keys(binding, None));
                    }
                    Event::Activate => false,
                    Event::Step(1) if !binding.single => has_key,
                    _ => return,
                };
                self.controls.capture = Some(Capture {
                    binding: n,
                    vodka: false,
                    add,
                    held: None,
                    armed: false,
                });
            }
        }
    }

    /// Makes `edit` in Vodka's file as it is now, and writes it if that changed.
    #[track_caller]
    fn edit_vodka(&mut self, edit: impl FnOnce(&[u8]) -> Vec<u8>) {
        self.read_controls();
        if self.controls.problem.is_some() {
            return;
        }
        let new = edit(&self.controls.bytes);
        if new == self.controls.bytes {
            return;
        }
        self.log_file_change("controls file", &self.controls.bytes, &new);
        match ini::save(&self.controls.path, &new) {
            Ok(()) => self.message.clear(),
            Err(error) => self.message = format!("Not saved: {error:#}"),
        }
        self.read_controls();
    }

    fn change_vodka_option(&mut self, option: vodka::Opt, event: Event) {
        let now = vodka::value(&self.controls.bytes, option);
        let values = option.values();
        let at = values.iter().position(|v| *v == now).unwrap_or(0) as i32;
        let value = match event {
            Event::Reset => option.default(),
            Event::Step(by) => values[(at + by).rem_euclid(values.len() as i32) as usize],
            Event::Activate => values[(at + 1) as usize % values.len()],
            Event::Set(_) => return,
        };
        self.edit_vodka(|bytes| vodka::set(bytes, option.key(), value));
    }

    /// The same page for Vodka: its own file, its own list of actions.
    fn vodka_control_rows(&self, running: Option<String>) -> Vec<MenuRow> {
        let bytes = &self.controls.bytes;
        let footnote = |default: String| format!("Reset Value: {default}\nApplies at once, also while the game runs.");
        let row = |action, group: &str, label: &str, control, about: &str, default: String| MenuRow {
            group: Some(group.to_owned()),
            action: Action::Controls(action),
            label: label.to_owned(),
            control,
            about: about.to_owned(),
            warning: running.clone(),
            flag: false,
            footnote: footnote(default),
            can_reset: true,
            lock: None,
        };
        if self.tab == 0 {
            let shown = |option: vodka::Opt, value: &str| match (option, value) {
                (vodka::Opt::AutoCenter, "on") => "Always",
                (vodka::Opt::AutoCenter, "auto") => "After a pause",
                (vodka::Opt::AutoCenter, _) => "Never",
                (_, "1") => "Yes",
                _ => "No",
            };
            return vodka::Opt::ALL
                .into_iter()
                .map(|option| {
                    let (group, label, about) = match option {
                        vodka::Opt::InvertY => ("Camera", "Invert look up / down", "Move the mouse forward to look down."),
                        vodka::Opt::WheelWeaponSwitch => ("Weapons", "Mouse wheel switches weapons", "Scroll the mouse wheel to change weapon."),
                        vodka::Opt::AutoCenter => ("Camera", "Camera auto-center", "Whether the camera swings back behind your vehicle.\n\nAfter a pause: it stays where you put it while you use the mouse, then returns."),
                        vodka::Opt::KeyboardDriving => ("Driving", "Keyboard driving", "Drive with the move keys: forward and back are gas and brake, left and right steer. The keys on the Driving tab work only with this on."),
                    };
                    let value = vodka::value(bytes, option);
                    row(
                        Row::VodkaOption(option),
                        group,
                        label,
                        Control::Pick(shown(option, &value).to_owned()),
                        about,
                        shown(option, option.default()).to_owned(),
                    )
                })
                .collect();
        }
        vodka::BINDINGS
            .iter()
            .enumerate()
            .filter(|(_, b)| b.group + 1 == self.tab)
            .map(|(n, binding)| {
                let keys = vodka::keys(bytes, binding);
                let listening = self.controls.capture.as_ref().filter(|c| c.vodka && c.binding == n);
                let replacing = listening.is_some_and(|c| !c.add);
                let mut out = row(
                    Row::VodkaBinding(n),
                    GROUPS[binding.group],
                    binding.label,
                    Control::Keys {
                        add: !keys.is_empty() && listening.is_none(),
                        keys: if replacing { Vec::new() } else { keys },
                        shared: Vec::new(),
                        listening: listening.is_some(),
                    },
                    binding.about,
                    key_list(&vodka::default_keys(binding)),
                );
                out.group = Some(GROUPS[binding.group].to_owned());
                out
            })
            .collect()
    }

    fn change_profile(&mut self, event: Event) {
        let now = self.controls.pending.unwrap_or(self.controls.doc.profile);
        let next = match event {
            Event::Reset => Profile::Classic,
            Event::Activate if self.controls.pending.take().is_some() => {
                return self.edit_controls(&Edit::Profile(now));
            }
            Event::Step(by) => {
                let at = Profile::ALL.iter().position(|p| *p == now).unwrap_or(0) as i32;
                Profile::ALL[(at + by).rem_euclid(Profile::ALL.len() as i32) as usize]
            }
            Event::Activate => {
                let at = Profile::ALL.iter().position(|p| *p == now).unwrap_or(0);
                Profile::ALL[(at + 1) % Profile::ALL.len()]
            }
            Event::Set(_) => return,
        };
        self.controls.pending = None;
        if next == self.controls.doc.profile {
            return;
        }
        if next != Profile::Custom && self.controls.doc.has_own_keys() {
            self.controls.pending = Some(next);
        } else {
            self.edit_controls(&Edit::Profile(next));
        }
    }

    fn change_control_option(&mut self, option: Opt, event: Event) {
        let env = self.control_env();
        let now = self.controls.doc.value(option, &env);
        let value = match (option, event) {
            (_, Event::Reset) => self.controls.doc.default_value(option, &env),
            (Opt::Sensitivity, event) => {
                let next = match event {
                    Event::Set(i) => {
                        let at = i as i32 + SENS_MIN;
                        ((at + SENS_STEP / 2) / SENS_STEP * SENS_STEP).max(SENS_MIN)
                    }
                    Event::Step(by) => sens_step(hundredths(&now), by),
                    _ => sens_step(hundredths(&now), 1),
                };
                format!("{:.2}", next as f32 / 100.0)
            }
            (_, Event::Set(_)) => return,
            (Opt::AutoCenter, event) => {
                let by = if let Event::Step(by) = event { by } else { 1 };
                let at = CENTERING.iter().position(|c| c.0 == now).unwrap_or(0) as i32;
                CENTERING[(at + by).rem_euclid(3) as usize].0.to_owned()
            }
            _ => if now == "1" { "0" } else { "1" }.to_owned(),
        };
        self.edit_controls(&Edit::Value(option, value));
    }

    /// Ends the wait with `vk`, or with no key at all.
    fn finish_capture(&mut self, vk: Option<u8>) {
        let Some(capture) = self.controls.capture.take() else {
            return;
        };
        if capture.vodka {
            let binding = &vodka::BINDINGS[capture.binding];
            let mut keys = if capture.add {
                vodka::keys(&self.controls.bytes, binding)
            } else {
                Vec::new()
            };
            match vk {
                Some(vk) if keys.contains(&vk) => return,
                Some(vk) => keys.push(vk),
                None if capture.add => return,
                None => {}
            }
            return self.edit_vodka(|bytes| vodka::set_keys(bytes, binding, &keys));
        }
        let binding = &BINDINGS[capture.binding];
        let mut keys = if capture.add {
            self.controls.doc.keys(binding, &self.control_env())
        } else {
            Vec::new()
        };
        match vk {
            Some(vk) if keys.contains(&vk) => return,
            Some(vk) => keys.push(vk),
            // "no key" while adding one means: never mind
            None if capture.add => return,
            None => {}
        }
        self.edit_controls(&Edit::Keys(binding, Some(keys)));
    }

    /// Takes the keyboard and mouse buttons for a waiting row, before the
    /// window acts on them.
    pub(super) fn capture_input(&mut self, input: &mut egui::RawInput) {
        let Some(capture) = &mut self.controls.capture else {
            return;
        };
        if !input.focused {
            self.controls.capture = None;
            return;
        }
        // `Some(None)`: a key LARP has no name for
        let mut pressed: Option<Option<u8>> = None;
        let mut cancel = false;
        let mut clear = false;
        input.events.retain(|event| {
            let got = match *event {
                egui::Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                } => {
                    cancel = true;
                    return false;
                }
                egui::Event::Key {
                    key: Key::Delete,
                    pressed: true,
                    ..
                } => {
                    clear = true;
                    return false;
                }
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat: false,
                    ..
                } => vk_of(key, physical_key),
                // egui turns Ctrl+C, X and V into these
                egui::Event::Copy => Some(b'C'),
                egui::Event::Cut => Some(b'X'),
                egui::Event::Paste(_) => Some(b'V'),
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } => {
                    // the window's own buttons still work
                    if pos.y < chrome::BAR {
                        cancel = true;
                        return true;
                    }
                    Some(mouse_vk(button))
                }
                egui::Event::Key { pressed: true, .. } | egui::Event::Text(_) => return false,
                _ => return true,
            };
            pressed.get_or_insert(got);
            false
        });
        let modifier = [
            (input.modifiers.shift, 0x10),
            (input.modifiers.ctrl, 0x11),
            (input.modifiers.alt, 0x12),
        ]
        .into_iter()
        .find_map(|(down, vk)| down.then_some(vk));
        if pressed.is_none() {
            match (capture.armed, modifier, capture.held) {
                (false, None, _) => capture.armed = true,
                (true, Some(vk), None) => capture.held = Some(vk),
                (true, None, Some(vk)) => pressed = Some(Some(vk)),
                _ => {}
            }
        }
        if cancel {
            self.controls.capture = None;
        } else if clear {
            self.finish_capture(None);
        } else if let Some(vk) = pressed {
            self.pad.used_keyboard();
            match vk {
                Some(0x79) => {
                    self.message = "F10 opens the game's own menu. Choose another key.".to_owned()
                }
                Some(vk) => self.finish_capture(Some(vk)),
                None => self.message = "That key cannot be used. Choose another one.".to_owned(),
            }
        }
    }

    /// The pad while a row waits for a key: B gives up, X leaves it without one.
    pub(super) fn capture_pad(&mut self, navs: &[Nav]) {
        if navs.contains(&Nav::Back) {
            self.controls.capture = None;
        } else if navs.contains(&Nav::Reset) {
            self.finish_capture(None);
        }
    }

    /// The right-hand panel, with the mouse's way to say yes to a preset.
    pub(super) fn controls_detail(&mut self, ui: &mut egui::Ui, row: &MenuRow) {
        let ask =
            matches!(row.action, Action::Controls(Row::Profile)) && self.controls.pending.is_some();
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if ask {
                let text = RichText::new("REPLACE MY KEYS").font(style::head(20.0));
                if ui.button(text).clicked() {
                    self.apply(&row.action, Event::Activate);
                }
                ui.add_space(8.0);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| super::detail(ui, row));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Key, sens_step, vk_of};

    #[test]
    fn keys_get_the_names_larp_reads() {
        assert_eq!(vk_of(Key::A, Some(Key::Q)), Some(b'A'));
        assert_eq!(vk_of(Key::Exclamationmark, Some(Key::Num1)), Some(b'1'));
        for (key, vk) in [
            (Key::Space, 0x20),
            (Key::ArrowUp, 0x26),
            (Key::OpenBracket, 0xDB),
            (Key::CloseBracket, 0xDD),
            (Key::Backtick, 0xC0),
            (Key::Plus, 0xBB),
            (Key::PageDown, 0x22),
            (Key::F12, 0x7B),
        ] {
            assert_eq!(vk_of(key, None), Some(vk), "{}", key.name());
        }
        assert_eq!(vk_of(Key::F13, None), None);
    }

    #[test]
    fn sensitivity_steps_go_to_the_next_round_value() {
        assert_eq!(sens_step(132, 1), 135);
        assert_eq!(sens_step(132, -1), 130);
        assert_eq!(sens_step(130, -1), 125);
        assert_eq!(sens_step(5, -1), 5);
    }
}
