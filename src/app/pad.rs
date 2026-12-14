//! Input that is not the keyboard: the gamepad, read by `gilrs` on its own
//! thread, and which kind of input the user used last (`Mode`), which decides
//! what the hint chips show. Keyboard and pad both end up as a `Nav`, so they
//! drive the same behaviour.

use eframe::egui;
use gilrs::{Axis, Button, EventType, Gilrs};
use std::{sync::mpsc, time::Duration};

/// What the user asked for, from whichever device.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    /// Enter, A: change the row, or play.
    Select,
    Reset,
    /// B, Esc: from a page to the sidebar.
    Back,
    TabPrev,
    TabNext,
    /// The page at this place in `PAGES`.
    Page(usize),
    PagePrev,
    PageNext,
}

/// The device the hints are written for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Keyboard,
    Pad,
}

/// What the pad thread passes on: only what the launcher looks at.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Raw {
    Button(Button, bool),
    Axis(Axis, f32),
    Gone,
}

/// How far a stick must be pushed to count.
const DEADZONE: f32 = 0.5;
/// A held direction repeats after this long, then at this pace.
const REPEAT_DELAY: f64 = 0.4;
const REPEAT_EVERY: f64 = 0.1;

/// Whether the pad may drive the launcher. This is the one place that keeps
/// it quiet while the game, which uses the same pad, has it.
pub fn listening(focused: bool, game_running: bool) -> bool {
    focused && !game_running
}

pub struct Pad {
    events: Option<mpsc::Receiver<Raw>>,
    mode: Mode,
    /// Dev flag: the mode is fixed and the pad is not read at all.
    pinned: bool,
    /// Up, down, left, right.
    dpad: [bool; 4],
    stick: (f32, f32),
    held: Option<(Nav, f64)>,
}

impl Pad {
    /// Starts the reader thread; every event wakes the window.
    pub fn new(ctx: &egui::Context, pinned: Option<Mode>) -> Self {
        let events = pinned.is_none().then(|| {
            let (sender, receiver) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || read(&sender, &ctx));
            receiver
        });
        Self {
            events,
            mode: pinned.unwrap_or_default(),
            pinned: pinned.is_some(),
            dpad: [false; 4],
            stick: (0.0, 0.0),
            held: None,
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// A direction is held down, so it must repeat without new events.
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// A key or the mouse was used.
    pub fn used_keyboard(&mut self) {
        if !self.pinned {
            self.mode = Mode::Keyboard;
        }
    }

    /// Everything the pad did since the last frame, as actions. Events are
    /// always read off the channel, and dropped unless `listening`.
    pub fn poll(&mut self, focused: bool, game_running: bool, now: f64) -> Vec<Nav> {
        let events: Vec<Raw> = self.events.iter().flat_map(|e| e.try_iter()).collect();
        self.handle(&events, listening(focused, game_running), now)
    }

    fn handle(&mut self, events: &[Raw], listening: bool, now: f64) -> Vec<Nav> {
        if !listening {
            self.dpad = [false; 4];
            self.stick = (0.0, 0.0);
            self.held = None;
            return Vec::new();
        }
        let mut navs = Vec::new();
        for &event in events {
            match event {
                Raw::Button(button, down) => {
                    if let Some(i) = DPAD.iter().position(|d| *d == button) {
                        self.dpad[i] = down;
                    }
                    if down {
                        self.mode = Mode::Pad;
                        navs.extend(button_nav(button));
                    }
                }
                Raw::Axis(axis, value) => {
                    match axis {
                        Axis::LeftStickX => self.stick.0 = value,
                        Axis::LeftStickY => self.stick.1 = value,
                        _ => {}
                    }
                    if is_stick(axis) && value.abs() >= DEADZONE {
                        self.mode = Mode::Pad;
                    }
                }
                Raw::Gone => {
                    self.dpad = [false; 4];
                    self.stick = (0.0, 0.0);
                }
            }
            navs.extend(self.direction(now));
        }
        navs.extend(self.direction(now));
        navs
    }

    /// The direction held now: once when it starts, again while it stays held.
    fn direction(&mut self, now: f64) -> Option<Nav> {
        let Some(dir) = self.dir() else {
            self.held = None;
            return None;
        };
        match self.held {
            Some((held, _)) if held != dir => {}
            Some((held, next)) if now >= next => {
                self.held = Some((held, now + REPEAT_EVERY));
                return Some(dir);
            }
            Some(_) => return None,
            None => {}
        }
        self.held = Some((dir, now + REPEAT_DELAY));
        Some(dir)
    }

    fn dir(&self) -> Option<Nav> {
        const NAVS: [Nav; 4] = [Nav::Up, Nav::Down, Nav::Left, Nav::Right];
        if let Some(i) = self.dpad.iter().position(|d| *d) {
            return Some(NAVS[i]);
        }
        let (x, y) = self.stick;
        if x.abs().max(y.abs()) < DEADZONE {
            return None;
        }
        // gilrs: up is positive
        Some(match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
            (true, true, _) => Nav::Right,
            (true, false, _) => Nav::Left,
            (false, _, true) => Nav::Up,
            (false, _, false) => Nav::Down,
        })
    }
}

const DPAD: [Button; 4] = [
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
];

fn is_stick(axis: Axis) -> bool {
    matches!(
        axis,
        Axis::LeftStickX | Axis::LeftStickY | Axis::RightStickX | Axis::RightStickY
    )
}

/// What a button does when pressed; the D-pad is a direction, handled apart.
fn button_nav(button: Button) -> Option<Nav> {
    Some(match button {
        Button::South => Nav::Select,
        Button::West => Nav::Reset,
        Button::East => Nav::Back,
        Button::LeftTrigger => Nav::TabPrev,
        Button::RightTrigger => Nav::TabNext,
        Button::LeftTrigger2 => Nav::PagePrev,
        Button::RightTrigger2 => Nav::PageNext,
        _ => return None,
    })
}

fn raw(event: EventType) -> Option<Raw> {
    match event {
        EventType::ButtonPressed(b, _) => Some(Raw::Button(b, true)),
        EventType::ButtonReleased(b, _) => Some(Raw::Button(b, false)),
        EventType::AxisChanged(a, v, _) if is_stick(a) => Some(Raw::Axis(a, v)),
        EventType::Disconnected => Some(Raw::Gone),
        _ => None,
    }
}

/// The reader thread. It ends when the window is gone, or at once when there
/// is no gamepad support on this machine.
fn read(sender: &mpsc::Sender<Raw>, ctx: &egui::Context) {
    let Ok(mut gilrs) = Gilrs::new() else {
        return;
    };
    loop {
        let Some(event) = gilrs.next_event_blocking(Some(Duration::from_secs(1))) else {
            continue;
        };
        if let Some(event) = raw(event.event) {
            if sender.send(event).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad() -> Pad {
        Pad {
            events: None,
            mode: Mode::Keyboard,
            pinned: false,
            dpad: [false; 4],
            stick: (0.0, 0.0),
            held: None,
        }
    }

    fn press(button: Button) -> Raw {
        Raw::Button(button, true)
    }

    #[test]
    fn buttons_map_to_actions() {
        let mut pad = pad();
        for (button, nav) in [
            (Button::South, Nav::Select),
            (Button::East, Nav::Back),
            (Button::LeftTrigger, Nav::TabPrev),
            (Button::RightTrigger, Nav::TabNext),
            (Button::LeftTrigger2, Nav::PagePrev),
            (Button::RightTrigger2, Nav::PageNext),
            (Button::DPadUp, Nav::Up),
        ] {
            assert_eq!(pad.handle(&[press(button)], true, 0.0), [nav]);
            pad.handle(&[Raw::Button(button, false)], true, 0.0);
        }
        assert_eq!(pad.handle(&[press(Button::West)], true, 0.0), [Nav::Reset]);
    }

    #[test]
    fn sticks_need_the_deadzone_and_repeat() {
        let mut pad = pad();
        assert!(
            pad.handle(&[Raw::Axis(Axis::LeftStickX, 0.3)], true, 0.0)
                .is_empty()
        );
        assert_eq!(pad.mode(), Mode::Keyboard);
        let down = Raw::Axis(Axis::LeftStickY, -0.9);
        assert_eq!(pad.handle(&[down], true, 1.0), [Nav::Down]);
        assert!(pad.handle(&[], true, 1.2).is_empty());
        assert_eq!(pad.handle(&[], true, 1.41), [Nav::Down]);
        assert!(pad.handle(&[], true, 1.45).is_empty());
        assert_eq!(pad.handle(&[], true, 1.52), [Nav::Down]);
        // let go, and the next push moves at once
        pad.handle(&[Raw::Axis(Axis::LeftStickY, 0.0)], true, 1.6);
        assert!(!pad.holding());
        assert_eq!(
            pad.handle(&[Raw::Axis(Axis::LeftStickY, 1.0)], true, 1.7),
            [Nav::Up]
        );
    }

    #[test]
    fn mode_follows_the_last_device() {
        let mut pad = pad();
        pad.handle(&[press(Button::West)], true, 0.0);
        assert_eq!(pad.mode(), Mode::Pad);
        pad.used_keyboard();
        assert_eq!(pad.mode(), Mode::Keyboard);
        pad.handle(&[Raw::Axis(Axis::RightStickX, 0.8)], true, 0.0);
        assert_eq!(pad.mode(), Mode::Pad);
        pad.pinned = true;
        pad.used_keyboard();
        assert_eq!(pad.mode(), Mode::Pad);
    }

    #[test]
    fn unfocused_or_game_running_drops_everything() {
        assert!(listening(true, false));
        assert!(!listening(false, false));
        assert!(!listening(true, true));
        let mut pad = pad();
        pad.handle(&[Raw::Button(Button::DPadDown, true)], true, 0.0);
        assert!(pad.holding());
        let events = [press(Button::South), press(Button::DPadUp)];
        assert!(pad.handle(&events, false, 1.0).is_empty());
        assert!(!pad.holding());
        // not even the mode changed
        let mut quiet = self::pad();
        quiet.handle(&events, false, 0.0);
        assert_eq!(quiet.mode(), Mode::Keyboard);
    }
}
