//! Vodka's `bindings.ini`, in its install folder: one `Name = Key, Key` line
//! per action. Vodka reloads the file when it is saved, also while playing.
//!
//! Edits work on whole lines and leave every other byte as it was. A key not
//! in the file is at the value Vodka's own file starts with.

use super::larp::controls::{parse_vk, vk_name};

pub use super::larp::controls::GROUPS;

pub struct Binding {
    /// The name on the line.
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    /// An index into `GROUPS`.
    pub group: usize,
    /// What Vodka's own file starts with.
    pub default: &'static str,
}

const fn bind(
    group: usize,
    key: &'static str,
    default: &'static str,
    label: &'static str,
    about: &'static str,
) -> Binding {
    Binding { key, label, about, group, default }
}

pub const BINDINGS: &[Binding] = &[
    bind(0, "MoveUp", "W", "Move forward / gas", "Walk forward. With keyboard driving on, also the gas."),
    bind(0, "MoveDown", "S", "Move back / brake", "Walk backward. With keyboard driving on, also brake and reverse."),
    bind(0, "MoveLeft", "A", "Move left / steer left", "Step left on foot, steer left in a vehicle."),
    bind(0, "MoveRight", "D", "Move right / steer right", "Step right on foot, steer right in a vehicle."),
    bind(0, "LookUp", "I", "Look up", "Turns the camera with a key while the mouse is still."),
    bind(0, "LookDown", "K", "Look down", "Turns the camera with a key while the mouse is still."),
    bind(0, "LookLeft", "J", "Look left", "Turns the camera with a key while the mouse is still."),
    bind(0, "LookRight", "L", "Look right", "Turns the camera with a key while the mouse is still."),
    bind(1, "A", "Shift, Enter", "Jump", "Jump on foot, confirm in menus."),
    bind(1, "X", "Space, X", "Melee", "Melee attack and nearby actions."),
    bind(1, "B", "R, Backspace", "Reload / crouch", "Reload or crouch on foot, go back in menus."),
    bind(1, "Y", "F", "Enter vehicle", "Get in, take over or get out of a vehicle."),
    bind(1, "LB", "Tab", "Weapon wheel", "Hold to choose a weapon or item."),
    bind(1, "RB", "Q, Mouse5", "Take cover", "Take cover on foot, fire from a vehicle."),
    bind(1, "LS", "Ctrl", "Sprint / horn", "Sprint or lean on foot."),
    bind(1, "RS", "C, Mouse3", "Look behind", "Look behind you."),
    bind(1, "Sprint", "none", "Auto-sprint key", "A key that taps A over and over while held, when Sprint Mode is tap."),
    bind(1, "Focus", "CapsLock, Mouse4", "Focus / special", "The game's focus and special ability."),
    bind(1, "Menu", "Esc", "Pause menu", "Open the pause menu."),
    bind(1, "View", "V", "Change camera", "Cycle the camera distance and view."),
    bind(1, "QuickThrow", "G", "Quick throw / detonate", "Throw a grenade or set off an explosive without the weapon wheel."),
    bind(1, "SwitchShoulder", "X", "Swap camera shoulder", "Move the over-the-shoulder camera to the other side."),
    bind(1, "Dive", "Ctrl", "Dive (underwater)", "Dive while swimming."),
    bind(2, "RT", "Mouse1", "Shoot / gas", "What the right trigger does: shoot, and gas in a vehicle."),
    bind(2, "LT", "Mouse2", "Aim / brake", "What the left trigger does: aim, and brake in a vehicle."),
    bind(2, "VehicleAim", "Mouse2", "Drive-by aim", "Aim from a vehicle without braking."),
    bind(3, "DpadUp", "Up", "D-pad up (phone)", "Phone, and up in menus."),
    bind(3, "DpadDown", "Down", "D-pad down", "Switch character, and down in menus."),
    bind(3, "DpadLeft", "Left", "D-pad left", "Context action, and left in menus."),
    bind(3, "DpadRight", "E, Right", "D-pad right", "Interact, and right in menus."),
    bind(4, "Handbrake", "Space", "Handbrake", "Needs keyboard driving."),
    bind(4, "Horn", "N", "Horn", "Hold to sound the horn. Needs keyboard driving."),
    bind(4, "Headlights", "H", "Headlights", "Turn the headlights on and off."),
    bind(5, "AircraftPitchForward", "Shift", "Nose down", "Pilot seat only."),
    bind(5, "AircraftPitchBack", "Ctrl", "Nose up", "Pilot seat only."),
    bind(5, "AircraftYawLeft", "Q", "Turn left (rudder)", "Pilot seat only."),
    bind(5, "AircraftYawRight", "E", "Turn right (rudder)", "Pilot seat only."),
    bind(5, "AircraftGear", "G", "Landing gear", "Pilot seat only."),
    bind(6, "RightStickMouse", "Alt", "Minigame mouse (hold)", "Hold to steer with the mouse in minigames such as lockpicking."),
];

/// A switch or choice on the General tab.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    InvertY,
    KeyboardDriving,
    WheelWeaponSwitch,
    AutoCenter,
}

impl Opt {
    pub const ALL: [Opt; 4] = [Self::InvertY, Self::AutoCenter, Self::WheelWeaponSwitch, Self::KeyboardDriving];

    pub fn key(self) -> &'static str {
        match self {
            Self::InvertY => "InvertY",
            Self::KeyboardDriving => "KeyboardDriving",
            Self::WheelWeaponSwitch => "WheelWeaponSwitch",
            Self::AutoCenter => "VehicleAutoCenter",
        }
    }

    pub fn default(self) -> &'static str {
        match self {
            Self::InvertY => "0",
            Self::KeyboardDriving | Self::WheelWeaponSwitch => "1",
            Self::AutoCenter => "off",
        }
    }

    /// Every value in the order a press goes through them.
    pub fn values(self) -> &'static [&'static str] {
        match self {
            Self::AutoCenter => &["on", "auto", "off"],
            _ => &["1", "0"],
        }
    }
}

/// The value on a line, lowercased name and trimmed value; the last line wins.
fn find(bytes: &[u8], name: &str) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|line| {
            let code = line.split(['#', ';']).next()?.trim_start_matches('\u{FEFF}');
            let (key, value) = code.split_once('=')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim().to_owned())
        })
        .last()
}

/// The keys a value names, each once.
fn keys_in(value: &str) -> Vec<u8> {
    let mut keys = Vec::new();
    for vk in value.split(',').filter_map(parse_vk) {
        if !keys.contains(&vk) {
            keys.push(vk);
        }
    }
    keys
}

/// What the file says for a binding, or Vodka's own start when it is not there.
pub fn keys(bytes: &[u8], binding: &Binding) -> Vec<u8> {
    keys_in(&find(bytes, binding.key).unwrap_or_else(|| binding.default.to_owned()))
}

pub fn default_keys(binding: &Binding) -> Vec<u8> {
    keys_in(binding.default)
}

pub fn value(bytes: &[u8], opt: Opt) -> String {
    find(bytes, opt.key())
        .filter(|v| opt.values().contains(&v.to_ascii_lowercase().as_str()))
        .map_or_else(|| opt.default().to_owned(), |v| v.to_ascii_lowercase())
}

/// `bytes` with `name = value` on the line that sets `name`, or one added.
pub fn set(bytes: &[u8], name: &str, value: &str) -> Vec<u8> {
    let lines: Vec<&[u8]> = bytes.split_inclusive(|&b| b == b'\n').collect();
    let at = lines.iter().rposition(|line| {
        let line = String::from_utf8_lossy(line);
        let code = line.split(['#', ';']).next().unwrap_or_default();
        code.split_once('=').is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case(name))
    });
    let eol = if bytes.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    let mut out = Vec::with_capacity(bytes.len() + 32);
    for (n, line) in lines.iter().enumerate() {
        if at == Some(n) {
            // the name keeps its spelling
            let eq = line.iter().position(|&b| b == b'=').unwrap_or(0);
            out.extend_from_slice(line[..eq].trim_ascii_end());
            out.extend_from_slice(format!(" = {value}{eol}").as_bytes());
        } else {
            out.extend_from_slice(line);
        }
    }
    if at.is_none() {
        if !out.is_empty() && !out.ends_with(b"\n") {
            out.extend_from_slice(eol.as_bytes());
        }
        out.extend_from_slice(format!("{name} = {value}{eol}").as_bytes());
    }
    out
}

/// A binding's keys as the file spells them; no key at all is `none`.
pub fn set_keys(bytes: &[u8], binding: &Binding, keys: &[u8]) -> Vec<u8> {
    let value = if keys.is_empty() {
        "none".to_owned()
    } else {
        keys.iter().map(|&vk| vk_name(vk)).collect::<Vec<_>>().join(", ")
    };
    set(bytes, binding.key, &value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &[u8] = b"# Save to reload\nSensitivity = 0.135\nHeadlights = H\nRT = Mouse1\nFocus = CapsLock, Mouse4\n";

    fn binding(name: &str) -> &'static Binding {
        BINDINGS.iter().find(|b| b.key == name).unwrap()
    }

    #[test]
    fn reads_the_file_and_falls_back_to_vodkas_own_keys() {
        assert_eq!(keys(FILE, binding("Headlights")), vec![b'H']);
        assert_eq!(keys(FILE, binding("Focus")), vec![0x14, 0x05]);
        assert_eq!(keys(FILE, binding("MoveUp")), vec![b'W']);
    }

    #[test]
    fn a_change_touches_one_line() {
        let new = set_keys(FILE, binding("Headlights"), &[b'U', 0x11]);
        assert_eq!(
            String::from_utf8_lossy(&new),
            "# Save to reload\nSensitivity = 0.135\nHeadlights = U, Ctrl\nRT = Mouse1\nFocus = CapsLock, Mouse4\n"
        );
        let added = set_keys(FILE, binding("Horn"), &[]);
        assert!(String::from_utf8_lossy(&added).ends_with("Horn = none\n"));
        assert_eq!(keys(&added, binding("Horn")), Vec::<u8>::new());
    }

    #[test]
    fn every_default_is_a_known_key() {
        for b in BINDINGS {
            let names = b.default.split(',').filter(|n| n.trim() != "none").count();
            assert_eq!(default_keys(b).len(), names, "{}", b.key);
        }
    }
}
