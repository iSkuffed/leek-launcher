//! The hint chips: key caps in keyboard mode, Xbox-style pad glyphs in pad
//! mode, all drawn with the painter. Every chip is `HEIGHT` tall.

use super::pad::Mode;
use crate::style::{self, INK};
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, Painter, Rect, Response, Sense, Ui, vec2,
};

pub const HEIGHT: f32 = 20.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chip {
    Key(&'static str),
    A,
    B,
    // no hint uses these two yet; they complete the set of face buttons
    #[allow(dead_code)]
    X,
    #[allow(dead_code)]
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    /// The D-pad with the up and down arms lit.
    DpadVertical,
    DpadHorizontal,
}

/// What a hint says in either mode.
#[derive(Clone, Copy)]
pub enum Prompt {
    Play,
    Select,
    Back,
    Move,
    Change,
    AddKey,
    Reset,
    TabPrev,
    TabNext,
    Tabs,
    Page,
}

impl Prompt {
    /// The chips to show. Empty: this mode has nothing to press for it.
    pub fn chips(self, mode: Mode) -> &'static [Chip] {
        use Chip::*;
        match (self, mode) {
            (Self::Play | Self::Select, Mode::Keyboard) => &[Key("Enter")],
            (Self::Play | Self::Select, Mode::Pad) => &[A],
            (Self::Back, Mode::Keyboard) => &[Key("Esc")],
            (Self::Back, Mode::Pad) => &[B],
            (Self::Move, Mode::Keyboard) => &[Key("⏶"), Key("⏷")],
            (Self::Move, Mode::Pad) => &[DpadVertical],
            (Self::Change, Mode::Keyboard) => &[Key("⏴"), Key("⏵")],
            (Self::Change, Mode::Pad) => &[DpadHorizontal],
            (Self::AddKey, Mode::Keyboard) => &[Key("⏵")],
            (Self::AddKey, Mode::Pad) => &[DpadHorizontal],
            (Self::Reset, Mode::Keyboard) => &[Key("Del")],
            (Self::Reset, Mode::Pad) => &[X],
            (Self::TabPrev, Mode::Keyboard) => &[Key("Q")],
            (Self::TabPrev, Mode::Pad) => &[Lb],
            (Self::TabNext, Mode::Keyboard) => &[Key("E")],
            (Self::TabNext, Mode::Pad) => &[Rb],
            (Self::Tabs, Mode::Keyboard) => &[Key("Q"), Key("E")],
            (Self::Tabs, Mode::Pad) => &[Lb, Rb],
            (Self::Page, Mode::Keyboard) => &[Key("1-8")],
            (Self::Page, Mode::Pad) => &[Lt, Rt],
        }
    }
}

const GREEN: Color32 = Color32::from_rgb(110, 200, 90);
const RED: Color32 = Color32::from_rgb(230, 80, 70);
const BLUE: Color32 = Color32::from_rgb(90, 150, 240);
const YELLOW: Color32 = Color32::from_rgb(245, 205, 70);

/// One chip, clickable like the key caps always were.
pub fn chip(ui: &mut Ui, chip: Chip) -> Response {
    if let Chip::Key(name) = chip {
        return style::key(ui, name);
    }
    let (width, radius) = match chip {
        Chip::Lb | Chip::Rb => (30.0, 4),
        Chip::Lt | Chip::Rt => (30.0, 10),
        _ => (HEIGHT, 10),
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let painter = ui.painter();
    let letter = |painter: &Painter, t: &str| {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            t,
            style::body(12.0),
            INK,
        );
    };
    match chip {
        Chip::A | Chip::B | Chip::X | Chip::Y => {
            let (color, t) = match chip {
                Chip::A => (GREEN, "A"),
                Chip::B => (RED, "B"),
                Chip::X => (BLUE, "X"),
                _ => (YELLOW, "Y"),
            };
            painter.circle_filled(rect.center(), HEIGHT / 2.0, color);
            letter(painter, t);
        }
        Chip::Lb | Chip::Rb | Chip::Lt | Chip::Rt => {
            let t = match chip {
                Chip::Lb => "LB",
                Chip::Rb => "RB",
                Chip::Lt => "LT",
                _ => "RT",
            };
            let fill = Color32::from_white_alpha(210);
            painter.rect_filled(rect, CornerRadius::same(radius), fill);
            letter(painter, t);
        }
        Chip::DpadVertical | Chip::DpadHorizontal => {
            dpad(painter, rect, chip == Chip::DpadVertical)
        }
        Chip::Key(_) => {}
    }
    response
}

/// A plus-shaped D-pad on a round plate; the lit arms are the ones that count.
fn dpad(painter: &Painter, rect: Rect, vertical: bool) {
    let c = rect.center();
    painter.circle_filled(c, HEIGHT / 2.0, Color32::from_white_alpha(210));
    let lit = |on: bool| if on { INK } else { INK.gamma_multiply(0.3) };
    // each arm: its direction, and whether it is a vertical one
    for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
        let up_down = dx == 0.0;
        let size = if up_down {
            vec2(5.0, 6.0)
        } else {
            vec2(6.0, 5.0)
        };
        let arm = Rect::from_center_size(c + vec2(dx, dy) * 4.0, size);
        painter.rect_filled(arm, 1.0, lit(up_down == vertical));
    }
    painter.rect_filled(Rect::from_center_size(c, vec2(5.0, 5.0)), 0.0, lit(false));
}
