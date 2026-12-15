//! LARP's `controls.ini`: keyboard and mouse bindings for the controller the
//! game sees. Everything here mirrors LARP's own reader and writer
//! (`crates/larp-hle/src/modules/gameinput/mouse.rs`): the action table, the
//! key names, the presets and how the profile is told from the keys.
//!
//! LARP honours the keys in the file whatever `profile` says, and works the
//! profile out from them. So a changed binding is written with
//! `profile = custom`, on top of the preset's keys.
//!
//! Edits work on whole lines and leave every other byte as it was.

use super::{env, ini};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Where a key counts: two actions clash only where both listen.
const FOOT: u8 = 1;
const DRIVE: u8 = 2;
const FLY: u8 = 4;

pub const GROUPS: [&str; 7] = [
    "Movement", "Actions", "Triggers", "D-pad", "Driving", "Flying", "Extras",
];

pub struct Binding {
    pub key: &'static str,
    aliases: &'static [&'static str],
    pub label: &'static str,
    pub about: &'static str,
    /// Where it is listed, an index into `GROUPS`.
    pub group: usize,
    /// LARP's built-in keys (the Modern layout); empty: none.
    built_in: &'static str,
    /// LARP reads only the first key.
    pub single: bool,
    context: u8,
}

const fn bind(
    group: usize,
    key: &'static str,
    aliases: &'static [&'static str],
    built_in: &'static str,
    label: &'static str,
    about: &'static str,
) -> Binding {
    let context = match group {
        4 => DRIVE,
        5 => FLY,
        _ => FOOT,
    };
    Binding { key, aliases, label, about, group, built_in, single: false, context }
}

impl Binding {
    const fn single(mut self) -> Binding {
        self.single = true;
        self
    }

    /// The movement keys also drive.
    const fn drives(mut self) -> Binding {
        self.context |= DRIVE;
        self
    }
}

/// Every binding LARP reads: its F10 list, then the few only the file has.
pub const BINDINGS: &[Binding] = &[
    bind(0, "move_up", &["moveup"], "W", "Move forward / gas", "Walk forward. With keyboard driving on, also the gas.").drives(),
    bind(0, "move_down", &["movedown"], "S", "Move back / brake", "Walk backward. With keyboard driving on, also brake and reverse.").drives(),
    bind(0, "move_left", &["moveleft"], "A", "Move left / steer left", "Step left on foot, steer left in a vehicle.").drives(),
    bind(0, "move_right", &["moveright"], "D", "Move right / steer right", "Step right on foot, steer right in a vehicle.").drives(),
    bind(0, "walk", &[], "", "Walk (hold)", "Hold to walk slowly."),
    bind(0, "right_stick_up", &["rightstickup"], "I", "Look up", "Turns the camera with a key while the mouse is still."),
    bind(0, "right_stick_down", &["rightstickdown"], "K", "Look down", "Turns the camera with a key while the mouse is still."),
    bind(0, "right_stick_left", &["rightstickleft"], "J", "Look left", "Turns the camera with a key while the mouse is still."),
    bind(0, "right_stick_right", &["rightstickright"], "L", "Look right", "Turns the camera with a key while the mouse is still."),
    bind(1, "sprint", &["a"], "Shift", "Jump", "Jump on foot, confirm in menus, handbrake in a vehicle."),
    bind(1, "jump", &["x"], "Space", "Melee", "Melee attack and nearby actions."),
    bind(1, "reload", &["b"], "R", "Reload / crouch", "Reload or crouch on foot, go back in menus."),
    bind(1, "enter_vehicle", &["y"], "F", "Enter vehicle", "Get in, take over or get out of a vehicle."),
    bind(1, "interact", &[], "E", "Interact", "Use what is in front of you."),
    bind(1, "weapon_wheel", &["lb"], "Tab", "Weapon wheel", "Hold to choose a weapon or item."),
    bind(1, "cover", &["rb"], "Q", "Take cover", "Take cover on foot, fire from a vehicle, switch panels in the weapon wheel."),
    bind(1, "crouch", &["ls"], "Ctrl", "Sprint / horn", "Sprint on foot, horn in a vehicle."),
    bind(1, "look_behind", &["rs"], "C", "Look behind", "Look behind you. An unused middle click does this too."),
    bind(1, "focus", &[], "CapsLock", "Focus / special", "The game's focus and special ability."),
    bind(1, "menu", &["start"], "Esc", "Pause menu", "Open the pause menu."),
    bind(1, "view", &["back", "select"], "V", "Change camera", "Cycle the camera distance and view."),
    bind(1, "map", &[], "M", "Map", "Another key beside Change camera. Left at its default, M opens the pause menu."),
    bind(1, "confirm", &[], "Enter", "Confirm (extra)", "Another key that confirms in menus."),
    bind(1, "cancel", &[], "Backspace", "Back (extra)", "Another key that goes back in menus."),
    bind(1, "pause", &[], "P", "Pause (extra)", "Another key that opens the pause menu."),
    bind(1, "melee", &[], "", "Melee (extra)", "Another key for melee."),
    bind(2, "shoot_key", &["rt"], "X", "Shoot / gas", "A keyboard key for what left click always does.").single(),
    bind(2, "aim_key", &["lt"], "Z", "Aim / brake", "A keyboard key for what right click always does.").single(),
    bind(2, "soft_trigger", &["softtrigger"], "", "Half trigger (hold)", "Hold to shoot or aim only part of the way, for delicate minigames."),
    bind(3, "dpad_up", &["dpadup"], "Up", "D-pad up (phone)", "Phone, and up in menus."),
    bind(3, "dpad_down", &["dpaddown"], "Down", "D-pad down", "Switch character, and down in menus."),
    bind(3, "dpad_left", &["dpadleft"], "Left", "D-pad left", "Context action, and left in menus."),
    bind(3, "dpad_right", &["dpadright"], "Right", "D-pad right", "Interact, and right in menus."),
    bind(4, "handbrake", &[], "Space", "Handbrake", "Needs keyboard driving.").single(),
    bind(4, "horn", &[], "", "Horn", "Hold to sound the horn. Needs keyboard driving."),
    bind(4, "radio_wheel", &[], "", "Radio / vehicle menu", "Radio and vehicle menu at the wheel. Needs keyboard driving."),
    bind(4, "headlights", &[], "", "Headlights", "Turn the headlights on and off. Needs keyboard driving."),
    bind(5, "flight_throttle_up", &["flightthrottleup"], "", "Throttle up / climb", "Pilot seat only: speed up a plane, climb in a helicopter."),
    bind(5, "flight_throttle_down", &["flightthrottledown"], "", "Throttle down / descend", "Pilot seat only: slow a plane, descend in a helicopter."),
    bind(5, "flight_yaw_left", &["flightyawleft"], "", "Turn left (rudder)", "Pilot seat only."),
    bind(5, "flight_yaw_right", &["flightyawright"], "", "Turn right (rudder)", "Pilot seat only."),
    bind(5, "flight_pitch_down", &["flightpitchdown"], "", "Nose down", "Pilot seat only."),
    bind(5, "flight_pitch_up", &["flightpitchup"], "", "Nose up", "Pilot seat only."),
    bind(5, "flight_roll_left", &["flightrollleft"], "", "Roll left", "Pilot seat only."),
    bind(5, "flight_roll_right", &["flightrollright"], "", "Roll right", "Pilot seat only."),
    bind(5, "flight_fire", &["flightfire"], "", "Fire", "Pilot seat only: fire the aircraft's weapons."),
    bind(5, "flight_gear", &["flightgear"], "", "Landing gear", "Pilot seat only."),
    bind(6, "right_stick_mouse", &[], "Alt", "Minigame mouse (hold)", "Hold to steer with the mouse in minigames such as lockpicking.").single(),
    bind(6, "left_stick_drag", &[], "", "Puzzle drag, left (hold)", "Hold and move the mouse to work a puzzle."),
    bind(6, "right_stick_drag", &[], "", "Puzzle drag, right (hold)", "Hold and move the mouse when a puzzle shows the right stick."),
];

/// LARP's `CLASSIC_PRESET`.
const CLASSIC: &[(&str, &str)] = &[
    ("move_up", "W"),
    ("move_down", "S"),
    ("move_left", "A"),
    ("move_right", "D"),
    ("walk", "G"),
    ("sprint", "SPACE"),
    ("jump", "B"),
    ("crouch", "SHIFT"),
    ("reload", "CTRL"),
    ("enter_vehicle", "F, E"),
    ("interact", "none"),
    ("weapon_wheel", "TAB"),
    ("cover", "Q, MOUSE3"),
    ("look_behind", "C"),
    ("focus", "CAPSLOCK"),
    ("confirm", "ENTER"),
    ("cancel", "BACKSPACE"),
    ("view", "V, M"),
    ("menu", "ESC"),
    ("pause", "P"),
    ("map", "none"),
    ("dpad_up", "UP, T"),
    ("dpad_down", "DOWN"),
    ("dpad_left", "LEFT"),
    ("dpad_right", "RIGHT"),
    ("aim_key", "Z"),
    ("shoot_key", "X"),
    ("handbrake", "SPACE"),
    ("right_stick_mouse", "ALT"),
    ("horn", "G"),
    ("radio_wheel", "Q"),
    ("headlights", "H"),
    ("left_stick_drag", "MOUSE4"),
    ("right_stick_drag", "R, MOUSE5"),
    ("flight_throttle_up", "W, NUMADD"),
    ("flight_throttle_down", "S, NUMSUBTRACT"),
    ("flight_yaw_left", "A, NUM7"),
    ("flight_yaw_right", "D, NUM9"),
    ("flight_pitch_down", "NUM8, I"),
    ("flight_pitch_up", "NUM5, K"),
    ("flight_roll_left", "NUM4, J"),
    ("flight_roll_right", "NUM6, L"),
    ("flight_fire", "SPACE, NUM0"),
    ("flight_gear", "G"),
];

/// Classic keys LARP fills into a Classic file written before they existed:
/// these and every `flight_*`.
const ADDED_LATER: &[&str] = &["radio_wheel", "headlights", "left_stick_drag", "right_stick_drag"];

const OLD_FLIGHT: &[(&str, &str)] = &[
    ("flight_throttle_up", "NUMADD"),
    ("flight_throttle_down", "NUMSUBTRACT"),
    ("flight_yaw_left", "Q, NUM7"),
    ("flight_yaw_right", "E, NUM9"),
    ("flight_pitch_down", "W, NUM8"),
    ("flight_pitch_up", "S, NUM5"),
    ("flight_roll_left", "A, NUM4"),
    ("flight_roll_right", "D, NUM6"),
];

const HEADER: &str = "# Mouse & Keyboard controls for larp (editable live via F10 -> Controls)\n";

// ---- keys -----------------------------------------------------------------

/// Names and virtual-key codes, LARP's spelling of each first.
const KEY_NAMES: &[(u8, &[&str])] = &[
    (0x01, &["Mouse1", "LMB", "LEFTMOUSE"]),
    (0x02, &["Mouse2", "RMB", "RIGHTMOUSE"]),
    (0x04, &["Mouse3", "MMB"]),
    (0x05, &["Mouse4", "XBUTTON1"]),
    (0x06, &["Mouse5", "XBUTTON2"]),
    (0x20, &["Space", "SPACEBAR"]),
    (0x10, &["Shift"]),
    (0xA0, &["LShift", "LEFT_SHIFT", "LEFTSHIFT"]),
    (0xA1, &["RShift", "RIGHT_SHIFT", "RIGHTSHIFT"]),
    (0x11, &["Ctrl", "CNTRL", "CONTROL"]),
    (0xA2, &["LCtrl", "LCONTROL", "LEFT_CTRL", "LEFTCTRL"]),
    (0xA3, &["RCtrl", "RCONTROL", "RIGHT_CTRL", "RIGHTCTRL"]),
    (0x12, &["Alt", "MENU"]),
    (0xA4, &["LAlt", "LMENU", "LEFT_ALT", "LEFTALT"]),
    (0xA5, &["RAlt", "RMENU", "RIGHT_ALT", "RIGHTALT"]),
    (0x09, &["Tab"]),
    (0x0D, &["Enter", "RETURN"]),
    (0x1B, &["Esc", "ESCAPE"]),
    (0x08, &["Backspace", "BACK"]),
    (0x26, &["Up", "ARROW_UP"]),
    (0x28, &["Down", "ARROW_DOWN"]),
    (0x25, &["Left", "ARROW_LEFT"]),
    (0x27, &["Right", "ARROW_RIGHT"]),
    (0x14, &["CapsLock", "CAPS"]),
    (0x2D, &["Insert", "INS"]),
    (0x2E, &["Delete", "DEL"]),
    (0x24, &["Home"]),
    (0x23, &["End"]),
    (0x21, &["PageUp", "PGUP"]),
    (0x22, &["PageDown", "PGDN"]),
    (0x70, &["F1"]),
    (0x71, &["F2"]),
    (0x72, &["F3"]),
    (0x73, &["F4"]),
    (0x74, &["F5"]),
    (0x75, &["F6"]),
    (0x76, &["F7"]),
    (0x77, &["F8"]),
    (0x78, &["F9"]),
    (0x79, &["F10"]),
    (0x7A, &["F11"]),
    (0x7B, &["F12"]),
    (0x60, &["Num0", "NUMPAD0"]),
    (0x61, &["Num1", "NUMPAD1"]),
    (0x62, &["Num2", "NUMPAD2"]),
    (0x63, &["Num3", "NUMPAD3"]),
    (0x64, &["Num4", "NUMPAD4"]),
    (0x65, &["Num5", "NUMPAD5"]),
    (0x66, &["Num6", "NUMPAD6"]),
    (0x67, &["Num7", "NUMPAD7"]),
    (0x68, &["Num8", "NUMPAD8"]),
    (0x69, &["Num9", "NUMPAD9"]),
    (0x6A, &["NumMultiply", "NUMPADMULTIPLY", "NUM*"]),
    (0x6B, &["NumAdd", "NUMPADADD", "NUMPLUS", "NUM+"]),
    (0x6D, &["NumSubtract", "NUMPADSUBTRACT", "NUMMINUS", "NUM-"]),
    (0x6E, &["NumDecimal", "NUMPADDECIMAL", "NUM."]),
    (0x6F, &["NumDivide", "NUMPADDIVIDE", "NUM/"]),
    (0xBD, &["Minus", "-"]),
    (0xBB, &["Equals", "PLUS", "="]),
    (0xBC, &["Comma", ","]),
    (0xBE, &["Period", "DOT", "."]),
    (0xBF, &["Slash", "/"]),
    (0xBA, &["Semicolon", ";"]),
    (0xDB, &["LBracket", "["]),
    (0xDD, &["RBracket", "]"]),
    (0xDC, &["Backslash", "\\"]),
    (0xC0, &["Grave", "TILDE", "`"]),
    (0xDE, &["Quote", "'"]),
];

pub fn parse_vk(name: &str) -> Option<u8> {
    let name = name.trim();
    if let &[b] = name.as_bytes()
        && b.is_ascii_alphanumeric()
    {
        return Some(b.to_ascii_uppercase());
    }
    if let Some(hex) = name.strip_prefix("0x").or_else(|| name.strip_prefix("0X"))
        && let Ok(vk) = u8::from_str_radix(hex, 16)
    {
        return Some(vk);
    }
    KEY_NAMES
        .iter()
        .find(|(_, names)| names.iter().any(|n| n.eq_ignore_ascii_case(name)))
        .map(|&(vk, _)| vk)
}

/// The name written to the file.
pub fn vk_name(vk: u8) -> String {
    if vk.is_ascii_uppercase() || vk.is_ascii_digit() {
        return (vk as char).to_string();
    }
    KEY_NAMES
        .iter()
        .find(|(code, _)| *code == vk)
        .map_or_else(|| format!("0x{vk:02X}"), |(_, names)| names[0].to_owned())
}

/// The name on screen.
pub fn key_label(vk: u8) -> String {
    let label = match vk {
        0x01 => "Left click",
        0x02 => "Right click",
        0x04 => "Middle click",
        0x05 => "Mouse 4",
        0x06 => "Mouse 5",
        0xA0 => "Left Shift",
        0xA1 => "Right Shift",
        0xA2 => "Left Ctrl",
        0xA3 => "Right Ctrl",
        0xA4 => "Left Alt",
        0xA5 => "Right Alt",
        0x26 => "Up arrow",
        0x28 => "Down arrow",
        0x25 => "Left arrow",
        0x27 => "Right arrow",
        0x14 => "Caps Lock",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x6A => "Numpad *",
        0x6B => "Numpad +",
        0x6D => "Numpad -",
        0x6E => "Numpad .",
        0x6F => "Numpad /",
        0xBD => "-",
        0xBB => "=",
        0xBC => ",",
        0xBE => ".",
        0xBF => "/",
        0xBA => ";",
        0xDB => "[",
        0xDD => "]",
        0xDC => "\\",
        0xC0 => "`",
        0xDE => "'",
        0x60..=0x69 => return format!("Numpad {}", vk - 0x60),
        _ => return vk_name(vk),
    };
    label.to_owned()
}

/// The keys a value names, each once; unknown names are passed over.
fn keys_in(value: &str) -> Vec<u8> {
    let mut keys = Vec::new();
    for vk in value.split(',').filter_map(parse_vk) {
        if !keys.contains(&vk) {
            keys.push(vk);
        }
    }
    keys
}

fn unbound(value: &str) -> bool {
    value.eq_ignore_ascii_case("none") || value.eq_ignore_ascii_case("unbound")
}

// ---- lines ----------------------------------------------------------------

type Entries = HashMap<String, String>;

/// The key a line sets, lowercased, and its value, as LARP reads them.
fn setting(line: &[u8]) -> Option<(String, String)> {
    let code = line.split(|b| matches!(b, b';' | b'#')).next()?;
    let code = String::from_utf8_lossy(code);
    let code = code.trim_start_matches('\u{FEFF}').trim();
    if code.starts_with('[') {
        return None;
    }
    let (key, value) = code.split_once('=')?;
    Some((key.trim().to_ascii_lowercase(), value.trim().to_owned()))
}

fn entries(bytes: &[u8]) -> Entries {
    bytes
        .split(|&b| b == b'\n')
        .filter_map(setting)
        .filter(|(key, value)| !key.is_empty() && !value.is_empty())
        .collect()
}

/// `bytes` with one line reading `names[0] = value`. `names` are the spellings
/// of one key in the order LARP prefers them: the line it reads gets the new
/// value and keeps its name and comment. Without one, a line is added.
fn upsert(bytes: &[u8], names: &[&str], value: &str) -> Vec<u8> {
    let lines: Vec<&[u8]> = bytes.split_inclusive(|&b| b == b'\n').collect();
    let last = |name: &str| {
        lines.iter().enumerate().rev().find_map(|(at, line)| {
            let (key, value) = setting(line)?;
            (key == name).then_some((at, value))
        })
    };
    let read = names.iter().find_map(|name| {
        let (at, value) = last(name)?;
        (unbound(&value) || !keys_in(&value).is_empty() || !is_binding(name) && !value.is_empty())
            .then_some(at)
    });
    let found = read.or_else(|| names.iter().find_map(|name| Some(last(name)?.0)));
    let mut out = Vec::with_capacity(bytes.len() + value.len() + 32);
    for (at, line) in lines.iter().enumerate() {
        if found != Some(at) {
            out.extend_from_slice(line);
            continue;
        }
        let eq = line.iter().position(|&b| b == b'=').unwrap_or(0) + 1;
        let body = line[eq..].trim_ascii_end();
        let (span, _) = ini::split_value(body);
        out.extend_from_slice(&line[..eq]);
        out.extend_from_slice(&body[..span.start]);
        if span.is_empty() {
            out.push(b' ');
        }
        out.extend_from_slice(value.as_bytes());
        out.extend_from_slice(&line[eq + span.end..]);
    }
    if found.is_none() {
        // the full name of an action, not its short alias
        let name = names.iter().find(|n| BINDINGS.iter().any(|b| b.key == **n)).unwrap_or(&names[0]);
        let eol = if bytes.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(eol.as_bytes());
        }
        out.extend_from_slice(format!("{name} = {value}{eol}").as_bytes());
    }
    out
}

/// `bytes` without the lines that set any of `names`. A comment at the end of
/// such a line stays, on a line of its own.
fn remove(bytes: &[u8], names: &[&str]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        if !setting(line).is_some_and(|(key, _)| names.contains(&key.as_str())) {
            out.extend_from_slice(line);
        } else if let Some(at) = line.iter().position(|&b| matches!(b, b';' | b'#')) {
            out.extend_from_slice(&line[at..]);
        }
    }
    out
}

// ---- bindings and profiles -------------------------------------------------

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    #[default]
    Classic,
    Modern,
    Custom,
}

impl Profile {
    pub const ALL: [Profile; 3] = [Profile::Classic, Profile::Modern, Profile::Custom];

    pub fn label(self) -> &'static str {
        match self {
            Profile::Classic => "Classic",
            Profile::Modern => "Modern",
            Profile::Custom => "Custom",
        }
    }

    fn value(self) -> &'static str {
        match self {
            Profile::Classic => "classic",
            Profile::Modern => "modern",
            Profile::Custom => "custom",
        }
    }

    fn parse(text: &str) -> Option<Profile> {
        match text.trim().to_ascii_lowercase().as_str() {
            "modern" | "default" => Some(Profile::Modern),
            "classic" => Some(Profile::Classic),
            "custom" => Some(Profile::Custom),
            _ => None,
        }
    }

    fn preset(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Profile::Classic => CLASSIC,
            Profile::Modern | Profile::Custom => &[],
        }
    }
}

impl Binding {
    /// Its spellings in the file, the one LARP prefers first.
    fn names(&self) -> Vec<&'static str> {
        let mut names = self.aliases.to_vec();
        if matches!(self.key, "menu" | "view") || self.key.starts_with("flight_") {
            names.insert(0, self.key);
        } else {
            names.push(self.key);
        }
        names
    }

    /// The keys the file gives it: empty for `none`, `None` when it is silent.
    fn configured(&self, entries: &Entries) -> Option<Vec<u8>> {
        self.names().into_iter().find_map(|name| {
            let value = entries.get(name)?;
            if unbound(value) {
                return Some(Vec::new());
            }
            Some(keys_in(value)).filter(|keys| !keys.is_empty())
        })
    }

    /// The keys LARP listens to for it.
    fn keys(&self, entries: &Entries, walk: Option<&str>) -> Vec<u8> {
        let mut keys = self.configured(entries).unwrap_or_else(|| {
            match (self.key, walk) {
                ("walk", Some(walk)) => keys_in(walk),
                _ => keys_in(self.built_in),
            }
        });
        if self.single {
            keys.truncate(1);
        }
        keys
    }
}

fn is_binding(name: &str) -> bool {
    BINDINGS.iter().any(|b| b.key == name || b.aliases.contains(&name))
}

fn binding_names() -> Vec<&'static str> {
    BINDINGS.iter().flat_map(Binding::names).collect()
}

fn has_binding(entries: &Entries, key: &str) -> bool {
    BINDINGS
        .iter()
        .find(|b| b.key == key)
        .is_some_and(|b| b.names().iter().any(|n| entries.contains_key(*n)))
}

fn preset_entries(profile: Profile) -> Entries {
    profile.preset().iter().map(|&(k, v)| (k.to_owned(), v.to_owned())).collect()
}

fn added_later(key: &str) -> bool {
    ADDED_LATER.contains(&key) || key.starts_with("flight_")
}

fn with_additions(entries: &Entries, profile: Profile) -> Entries {
    let mut filled = entries.clone();
    for &(key, value) in profile.preset() {
        if added_later(key) && !has_binding(entries, key) {
            filled.insert(key.to_owned(), value.to_owned());
        }
    }
    filled
}

/// Whether two files bind the same keys.
fn same_keys(a: &Entries, b: &Entries) -> bool {
    // a `map` key that is named goes to the camera, the built-in one to the menu
    let named_map = |e: &Entries| e.get("map").is_some_and(|v| !keys_in(v).is_empty());
    named_map(a) == named_map(b) && BINDINGS.iter().all(|bind| bind.keys(a, None) == bind.keys(b, None))
}

fn matches_preset(entries: &Entries, profile: Profile) -> bool {
    same_keys(&preset_entries(profile), &with_additions(entries, profile))
}

/// Older stock layouts LARP still takes for Classic.
fn matches_old_classic(entries: &Entries) -> bool {
    let set = |map: &mut Entries, key: &str, value: &str| {
        map.insert(key.to_owned(), value.to_owned());
    };
    let before_drag = |mut actual: Entries, mut previous: Entries| {
        set(&mut previous, "right_stick_drag", "MOUSE5");
        if !entries.contains_key("right_stick_drag") {
            set(&mut actual, "right_stick_drag", "MOUSE5");
        }
        if same_keys(&actual, &previous) {
            return true;
        }
        set(&mut previous, "cover", "Q");
        set(&mut previous, "jump", "MOUSE3, B");
        if same_keys(&actual, &previous) {
            return true;
        }
        set(&mut previous, "jump", "none");
        set(&mut previous, "melee", "MOUSE3, B");
        same_keys(&actual, &previous)
    };
    let mut previous = preset_entries(Profile::Classic);
    let mut actual = with_additions(entries, Profile::Classic);
    if before_drag(actual.clone(), previous.clone()) {
        return true;
    }
    for &(key, value) in OLD_FLIGHT {
        set(&mut previous, key, value);
        if !has_binding(entries, key) {
            set(&mut actual, key, value);
        }
    }
    same_keys(&actual, &previous) || before_drag(actual, previous)
}

/// LARP's `infer_profile`.
fn infer(entries: &Entries) -> Profile {
    let classic = || {
        !binding_names().iter().any(|name| entries.contains_key(*name))
            || matches_preset(entries, Profile::Classic)
            || matches_old_classic(entries)
    };
    match entries.get("profile").and_then(|v| Profile::parse(v)) {
        Some(Profile::Classic) | None if classic() => Profile::Classic,
        Some(Profile::Modern) | None if matches_preset(entries, Profile::Modern) => Profile::Modern,
        _ => Profile::Custom,
    }
}

/// `bytes` with every binding replaced by `profile`'s. Custom keeps them.
fn apply_profile(bytes: &[u8], profile: Profile) -> Vec<u8> {
    let mut out = bytes.to_vec();
    if profile != Profile::Custom {
        let preset = profile.preset();
        let dropped: Vec<&str> = binding_names()
            .into_iter()
            .filter(|name| !preset.iter().any(|(key, _)| key == name))
            .collect();
        out = remove(&out, &dropped);
        for &(key, value) in preset {
            out = upsert(&out, &[key], value);
        }
    }
    upsert(&out, &["profile"], profile.value())
}

/// The text LARP works from once it has loaded `bytes`, and its profile.
fn normalize(bytes: &[u8]) -> (Vec<u8>, Profile) {
    let read = entries(bytes);
    let profile = infer(&read);
    let mut out = bytes.to_vec();
    if profile == Profile::Classic {
        if matches_preset(&read, profile) {
            for &(key, value) in profile.preset() {
                if added_later(key) && !has_binding(&read, key) {
                    out = upsert(&out, &[key], value);
                }
            }
        } else {
            out = apply_profile(&out, profile);
        }
    }
    (out, profile)
}

// ---- options ---------------------------------------------------------------

/// A mouse or driving setting. Values are the file's own: `1.32`, `1`/`0`,
/// and `1`/`auto`/`0` for the camera.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    Sensitivity,
    InvertY,
    WheelInvert,
    AutoCenter,
    KeyboardDriving,
}

impl Opt {
    fn names(self) -> &'static [&'static str] {
        match self {
            Opt::Sensitivity => &["sensitivity", "mouse_sensitivity"],
            Opt::InvertY => &["invert_y"],
            Opt::WheelInvert => &["wheel_invert"],
            Opt::AutoCenter => &["vehicle_auto_center"],
            Opt::KeyboardDriving => &["keyboard_driving"],
        }
    }

    /// The variable that counts while the file has no line.
    fn env(self) -> &'static str {
        match self {
            Opt::Sensitivity => "LARP_MOUSE_SENS",
            Opt::InvertY => "LARP_MOUSE_INVERT_Y",
            Opt::WheelInvert => "LARP_WHEEL_SCROLL_INVERT",
            Opt::AutoCenter => "LARP_VEHICLE_AUTO_CENTER",
            Opt::KeyboardDriving => "LARP_KEYBOARD_DRIVING",
        }
    }
}

fn on_off(value: &str) -> &'static str {
    let on = value == "1" || value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("on");
    if on { "1" } else { "0" }
}

fn auto_center(value: &str) -> Option<&'static str> {
    match value.trim().to_ascii_lowercase().as_str() {
        "auto" | "delay" | "pc" => Some("auto"),
        "0" | "off" | "false" | "no" => Some("0"),
        "1" | "on" | "true" | "yes" => Some("1"),
        _ => None,
    }
}

// ---- the file --------------------------------------------------------------

/// The launch environment's value of a variable.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// A `controls.ini` as LARP reads it.
#[derive(Debug, Default)]
pub struct Doc {
    pub profile: Profile,
    entries: Entries,
}

impl Doc {
    pub fn read(bytes: &[u8]) -> Doc {
        let (text, profile) = normalize(bytes);
        Doc { profile, entries: entries(&text) }
    }

    /// The keys LARP listens to for `binding`.
    pub fn keys(&self, binding: &Binding, env: Env<'_>) -> Vec<u8> {
        binding.keys(&self.entries, env("LARP_WALK_KEY").as_deref())
    }

    /// The keys it has when the file says nothing about it.
    pub fn default_keys(&self, binding: &Binding, env: Env<'_>) -> Vec<u8> {
        binding.keys(&Entries::new(), env("LARP_WALK_KEY").as_deref())
    }

    /// Whether the player has keys that a preset would replace.
    pub fn has_own_keys(&self) -> bool {
        self.profile == Profile::Custom
            && !matches_preset(&self.entries, Profile::Classic)
            && !matches_preset(&self.entries, Profile::Modern)
    }

    pub fn value(&self, opt: Opt, env: Env<'_>) -> String {
        let written = opt.names().iter().find_map(|name| self.entries.get(*name));
        let written = written.map(String::as_str);
        let fallback = env(opt.env());
        match opt {
            Opt::Sensitivity => {
                let number = |v: &str| v.trim().parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.01);
                let value = written
                    .and_then(number)
                    .or_else(|| fallback.as_deref().and_then(number).filter(|v| *v > 0.05));
                format!("{:.2}", value.unwrap_or(1.0))
            }
            Opt::InvertY | Opt::WheelInvert => match written {
                Some(v) => on_off(v),
                None if fallback.as_deref().is_some_and(|v| v.trim() == "1") => "1",
                None => "0",
            }
            .to_owned(),
            Opt::AutoCenter => written
                .and_then(auto_center)
                .or_else(|| fallback.as_deref().and_then(auto_center))
                .unwrap_or("1")
                .to_owned(),
            Opt::KeyboardDriving => match (written, fallback.as_deref()) {
                (Some(v), _) => on_off(v),
                (None, Some(v)) => on_off(if v.trim() == "1" { "1" } else { "0" }),
                (None, None) if self.profile == Profile::Classic => "1",
                (None, None) => "0",
            }
            .to_owned(),
        }
    }

    pub fn default_value(&self, opt: Opt, env: Env<'_>) -> String {
        Doc { profile: self.profile, entries: Entries::new() }.value(opt, env)
    }
}

/// One change the player made.
pub enum Edit<'a> {
    Profile(Profile),
    /// The action's keys; `None` puts its default back.
    Keys(&'a Binding, Option<Vec<u8>>),
    Value(Opt, String),
}

/// `bytes` with `edit` made. The same bytes when nothing would change.
pub fn apply(bytes: &[u8], edit: &Edit<'_>, env: Env<'_>) -> Vec<u8> {
    let doc = Doc::read(bytes);
    let start = if bytes.is_empty() { HEADER.as_bytes() } else { bytes };
    // LARP turns keyboard driving on for Classic alone when the file does not
    // say, so a change of profile has to write down what it was.
    let keep_driving = |text: Vec<u8>| {
        if doc.entries.contains_key("keyboard_driving") {
            text
        } else {
            upsert(&text, &["keyboard_driving"], &doc.value(Opt::KeyboardDriving, env))
        }
    };
    match edit {
        Edit::Value(opt, value) => {
            if doc.value(*opt, env) == *value {
                return bytes.to_vec();
            }
            upsert(start, opt.names(), value)
        }
        Edit::Profile(profile) => {
            if doc.profile == *profile {
                return bytes.to_vec();
            }
            keep_driving(apply_profile(&normalize(start).0, *profile))
        }
        Edit::Keys(binding, keys) => {
            let new = keys.clone().unwrap_or_else(|| doc.default_keys(binding, env));
            if new == doc.keys(binding, env) {
                return bytes.to_vec();
            }
            let (text, _) = normalize(start);
            let text = match keys {
                None => remove(&text, &binding.names()),
                Some(keys) if keys.is_empty() => upsert(&text, &binding.names(), "none"),
                Some(keys) => {
                    let names: Vec<String> = keys.iter().map(|&vk| vk_name(vk)).collect();
                    upsert(&text, &binding.names(), &names.join(", "))
                }
            };
            keep_driving(upsert(&text, &["profile"], Profile::Custom.value()))
        }
    }
}

/// The actions, other than `of`, that listen to one of its keys at the same
/// time, with that key.
pub fn sharing(keys: &[Vec<u8>], of: usize) -> Vec<(usize, u8)> {
    let mut found = Vec::new();
    for &vk in &keys[of] {
        for (n, other) in keys.iter().enumerate() {
            if n != of && BINDINGS[n].context & BINDINGS[of].context != 0 && other.contains(&vk) {
                found.push((n, vk));
            }
        }
    }
    found
}

/// The D-pad direction LARP always presses for this number key on foot.
pub fn fixed_use(of: usize, keys: &[u8]) -> Option<(u8, &'static str)> {
    if BINDINGS[of].context & FOOT == 0 {
        return None;
    }
    let fixed = [(b'1', "dpad_up"), (b'2', "dpad_down"), (b'3', "dpad_left"), (b'4', "dpad_right")];
    fixed
        .into_iter()
        .find(|(vk, key)| keys.contains(vk) && BINDINGS[of].key != *key)
        .map(|(vk, key)| {
            let label = BINDINGS.iter().find(|b| b.key == key).map_or("", |b| b.label);
            (vk, label)
        })
}

/// The `controls.ini` LARP will use: the first of the places it looks in that
/// has one, else where it makes one.
pub fn locate(build: &Path, data_home: &Path, explicit: Option<&str>) -> PathBuf {
    // `LARP_CONTROLS_INI`, as Wine sees it: `Z:` is the root
    let explicit = explicit
        .map(|p| p.trim().trim_matches('"'))
        .filter(|p| !p.is_empty())
        .map(|p| match p.strip_prefix("Z:").or_else(|| p.strip_prefix("z:")) {
            Some(rest) => PathBuf::from(rest.replace('\\', "/")),
            None => PathBuf::from(p),
        });
    let settings = env::find_settings(data_home);
    let places = [
        explicit.clone(),
        Some(build.join("controls.ini")),
        Some(build.join("data/7952987A/controls.ini")),
        Some(build.join("bin/controls.ini")),
        settings.and_then(|s| Some(s.parent()?.join("controls.ini"))),
    ];
    places
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .or(explicit)
        .unwrap_or_else(|| build.join("controls.ini"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    fn bind_of(key: &str) -> (usize, &'static Binding) {
        BINDINGS.iter().enumerate().find(|(_, b)| b.key == key).expect(key)
    }

    fn keys(text: &[u8], key: &str) -> Vec<u8> {
        Doc::read(text).keys(bind_of(key).1, &no_env)
    }

    fn text(bytes: Vec<u8>) -> String {
        String::from_utf8(bytes).unwrap()
    }

    const MINE: &str = "# mine\r\nprofile = custom\r\nkeyboard_driving = 1\r\nsensitivity = 1.32 ; fast\r\nsprint = Space\r\njump = Mouse3\r\nmystery = 7 # keep\r\ncrouch = Shift\r\nvehicle_auto_center = auto\r\n";

    #[test]
    fn a_change_alters_only_its_own_line() {
        let jump = bind_of("jump").1;
        let out = apply(MINE.as_bytes(), &Edit::Keys(jump, Some(vec![b'V'])), &no_env);
        assert_eq!(text(out), MINE.replace("jump = Mouse3", "jump = V"));
        let out = apply(MINE.as_bytes(), &Edit::Value(Opt::Sensitivity, "1.35".into()), &no_env);
        assert_eq!(text(out), MINE.replace("1.32 ; fast", "1.35 ; fast"));
        // an action is added under its full name, not the short alias
        let out = apply(MINE.as_bytes(), &Edit::Keys(bind_of("reload").1, Some(vec![b'T'])), &no_env);
        assert_eq!(text(out), format!("{MINE}reload = T\r\n"));
        // a missing key is added at the end, and nothing else moves
        let out = apply(MINE.as_bytes(), &Edit::Value(Opt::InvertY, "1".into()), &no_env);
        assert_eq!(text(out), format!("{MINE}invert_y = 1\r\n"));
    }

    #[test]
    fn an_unchanged_value_writes_nothing() {
        let jump = bind_of("jump").1;
        for edit in [
            Edit::Keys(jump, Some(vec![0x04])),
            Edit::Value(Opt::Sensitivity, "1.32".into()),
            Edit::Value(Opt::WheelInvert, "0".into()),
            Edit::Profile(Profile::Custom),
        ] {
            assert_eq!(apply(MINE.as_bytes(), &edit, &no_env), MINE.as_bytes());
        }
        assert!(apply(b"", &Edit::Keys(jump, Some(vec![b'B'])), &no_env).is_empty());
    }

    #[test]
    fn rebinding_on_classic_becomes_custom_with_the_classic_keys() {
        for start in [&b""[..], b"profile = classic\n", b"; note\nsensitivity = 2\n"] {
            assert_eq!(Doc::read(start).profile, Profile::Classic);
            let out = apply(start, &Edit::Keys(bind_of("jump").1, Some(vec![b'V'])), &no_env);
            let doc = Doc::read(&out);
            assert_eq!(doc.profile, Profile::Custom);
            assert_eq!(keys(&out, "jump"), [b'V']);
            assert_eq!(keys(&out, "sprint"), [0x20]);
            assert_eq!(keys(&out, "cover"), [b'Q', 0x04]);
            assert_eq!(doc.value(Opt::KeyboardDriving, &no_env), "1");
            let out = text(out);
            assert!(out.starts_with(if start.starts_with(b";") { "; note\n" } else { "" }), "{out}");
        }
    }

    #[test]
    fn the_profile_follows_the_keys_as_in_larp() {
        // edited but still calling itself classic: LARP takes the keys, as Custom
        assert_eq!(Doc::read(b"profile = classic\nsprint = K\n").profile, Profile::Custom);
        assert_eq!(keys(b"profile = classic\nsprint = K\n", "sprint"), [b'K']);
        assert_eq!(Doc::read(b"profile = modern\n").profile, Profile::Modern);
        assert_eq!(keys(b"profile = modern\n", "sprint"), [0x10]);
        let classic = apply(b"profile = modern\n", &Edit::Profile(Profile::Classic), &no_env);
        assert_eq!(Doc::read(&classic).profile, Profile::Classic);
        assert_eq!(keys(&classic, "sprint"), [0x20]);
        // and back: keyboard driving stays as it was
        let modern = apply(&classic, &Edit::Profile(Profile::Modern), &no_env);
        let doc = Doc::read(&modern);
        assert_eq!(doc.profile, Profile::Modern);
        assert_eq!(doc.value(Opt::KeyboardDriving, &no_env), "0");
        assert_eq!(keys(&modern, "sprint"), [0x10]);
    }

    #[test]
    fn a_preset_keeps_options_comments_and_unknown_keys() {
        let out = text(apply(MINE.as_bytes(), &Edit::Profile(Profile::Modern), &no_env));
        for kept in ["# mine", "sensitivity = 1.32 ; fast", "mystery = 7 # keep", "vehicle_auto_center = auto"] {
            assert!(out.contains(kept), "{out}");
        }
        assert!(!out.contains("sprint"), "{out}");
        assert!(out.contains("profile = modern"));
    }

    #[test]
    fn default_none_and_aliases() {
        let sprint = bind_of("sprint").1;
        let out = apply(MINE.as_bytes(), &Edit::Keys(sprint, None), &no_env);
        assert_eq!(text(out), MINE.replace("sprint = Space\r\n", ""));
        let out = apply(MINE.as_bytes(), &Edit::Keys(sprint, Some(Vec::new())), &no_env);
        assert_eq!(text(out), MINE.replace("sprint = Space", "sprint = none"));
        // LARP prefers the alias, so that is the line to change
        let file = b"profile = custom\nA = K\nsprint = J\n";
        assert_eq!(keys(file, "sprint"), [b'K']);
        let out = apply(file, &Edit::Keys(sprint, Some(vec![b'L'])), &no_env);
        assert_eq!(keys(&out, "sprint"), [b'L']);
        assert!(text(out).starts_with("profile = custom\nA = L\nsprint = J\n"));
    }

    #[test]
    fn every_name_reads_back_and_sharing_respects_the_seat() {
        for &(vk, names) in KEY_NAMES {
            for name in names {
                assert_eq!(parse_vk(name), Some(vk), "{name}");
            }
        }
        for (_, value) in CLASSIC.iter().filter(|(_, v)| !unbound(v)) {
            assert_eq!(keys_in(value).len(), value.split(',').count(), "{value}");
        }
        let doc = Doc::read(b"");
        let all: Vec<_> = BINDINGS.iter().map(|b| doc.keys(b, &no_env)).collect();
        // the stock layout shares keys across seats only
        for (n, bind) in BINDINGS.iter().enumerate() {
            assert!(sharing(&all, n).is_empty(), "{} {:?}", bind.key, sharing(&all, n));
        }
        let mine = Doc::read(MINE.replace("Mouse3", "Space").as_bytes());
        let all: Vec<_> = BINDINGS.iter().map(|b| mine.keys(b, &no_env)).collect();
        let (jump, _) = bind_of("jump");
        let (sprint, _) = bind_of("sprint");
        assert_eq!(sharing(&all, jump), [(sprint, 0x20)]);
        assert_eq!(sharing(&all, sprint), [(jump, 0x20)]);
    }

    #[cfg(unix)]
    #[test]
    fn writing_to_disk_changes_one_line_and_keeps_the_mode() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("scratch/test-controls");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = locate(&dir, &dir, None);
        assert_eq!(path, dir.join("controls.ini"));
        std::fs::write(&path, MINE).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let new = apply(MINE.as_bytes(), &Edit::Value(Opt::WheelInvert, "1".into()), &no_env);
        ini::save(&path, &new).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), new);
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
