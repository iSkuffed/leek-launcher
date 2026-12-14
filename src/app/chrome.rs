//! The window's own frame: it has no OS titlebar or borders, so this draws
//! the minimize and close buttons, moves the window by its top strip, and
//! resizes it from invisible edges. The window may not be maximized, and it
//! may not grow past a share of the monitor.

use crate::style;
use eframe::egui::{
    self, Area, CursorIcon, Id, IconData, Order, Rect, Sense, Stroke, Ui, ViewportCommand,
    pos2, vec2, viewport::ResizeDirection,
};

/// The largest the window may be, as a share of the monitor.
const MAX_SHARE_OF_MONITOR: f32 = 0.85;
pub const MIN_SIZE: [f32; 2] = [980.0, 620.0];
/// The strip along the top that moves the window; the buttons are as tall.
pub const BAR: f32 = 32.0;
const BUTTON: egui::Vec2 = vec2(46.0, BAR);
const EDGE: f32 = 6.0;

#[derive(Default)]
pub struct Chrome {
    /// The monitor the size limit was worked out for.
    capped_for: Option<egui::Vec2>,
}

impl Chrome {
    /// Once a frame, after the pages: the limits, the buttons and the edges.
    pub fn show(&mut self, ctx: &egui::Context) {
        self.limit_size(ctx);
        let screen = ctx.content_rect();
        buttons(ctx, screen);
        edges(ctx, screen);
    }

    fn limit_size(&mut self, ctx: &egui::Context) {
        let (monitor, maximized, size) = ctx.input(|i| {
            let v = i.viewport();
            (v.monitor_size, v.maximized, v.inner_rect.map(|r| r.size()))
        });
        // the window manager may maximize it (a double-click, Meta+Up)
        if maximized == Some(true) {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
        }
        // the monitor is unknown on the first frames
        let Some(monitor) = monitor.filter(|m| m.x > 1.0 && m.y > 1.0) else {
            return;
        };
        if self.capped_for == Some(monitor) {
            return;
        }
        self.capped_for = Some(monitor);
        let max = (monitor * MAX_SHARE_OF_MONITOR).max(vec2(MIN_SIZE[0], MIN_SIZE[1]));
        ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(max));
        // a window already past it is brought down
        if let Some(size) = size
            && (size.x > max.x || size.y > max.y)
        {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.min(max)));
        }
    }
}

/// Moves the window while `rect` is dragged. A double-click does nothing.
pub fn drag_handle(ui: &Ui, rect: Rect, id: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::drag());
    if response.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}

fn buttons(ctx: &egui::Context, screen: Rect) {
    let at = pos2(screen.right() - 2.0 * BUTTON.x, screen.top());
    Area::new(Id::new("window-buttons"))
        .order(Order::Foreground)
        .fixed_pos(at)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            ui.horizontal(|ui| {
                let (response, painter) = ui.allocate_painter(BUTTON, Sense::click());
                if response.hovered() {
                    painter.rect_filled(response.rect, 0.0, egui::Color32::from_white_alpha(24));
                }
                let c = response.rect.center();
                let stroke = Stroke::new(1.3_f32, style::TEXT);
                painter.hline(c.x - 6.0..=c.x + 6.0, c.y, stroke);
                if response.on_hover_cursor(CursorIcon::Default).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                }

                let (response, painter) = ui.allocate_painter(BUTTON, Sense::click());
                if response.hovered() {
                    painter.rect_filled(response.rect, 0.0, style::PINK);
                }
                let c = response.rect.center();
                let (a, b) = (vec2(5.5, 5.5), vec2(5.5, -5.5));
                painter.line_segment([c - a, c + a], stroke);
                painter.line_segment([c - b, c + b], stroke);
                if response.on_hover_cursor(CursorIcon::Default).clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
}

/// Invisible strips around the window that resize it, as the OS would.
fn edges(ctx: &egui::Context, screen: Rect) {
    use ResizeDirection::*;
    let (l, r, t, b) = (screen.left(), screen.right(), screen.top(), screen.bottom());
    let at = |x, y, w, h| Rect::from_min_size(pos2(x, y), vec2(w, h));
    let corner = EDGE * 2.0;
    // corners last, so they win where they overlap the sides
    let strips: [(ResizeDirection, Rect, CursorIcon); 8] = [
        (North, at(l, t, r - l, EDGE), CursorIcon::ResizeNorth),
        (South, at(l, b - EDGE, r - l, EDGE), CursorIcon::ResizeSouth),
        (West, at(l, t, EDGE, b - t), CursorIcon::ResizeWest),
        (East, at(r - EDGE, t, EDGE, b - t), CursorIcon::ResizeEast),
        (NorthWest, at(l, t, corner, corner), CursorIcon::ResizeNorthWest),
        (NorthEast, at(r - corner, t, corner, corner), CursorIcon::ResizeNorthEast),
        (SouthWest, at(l, b - corner, corner, corner), CursorIcon::ResizeSouthWest),
        (SouthEast, at(r - corner, b - corner, corner, corner), CursorIcon::ResizeSouthEast),
    ];
    for (n, (direction, rect, cursor)) in strips.into_iter().enumerate() {
        Area::new(Id::new(("window-edge", n)))
            .order(Order::Foreground)
            .fixed_pos(rect.min)
            .sense(Sense::hover())
            .show(ctx, |ui| {
                let response = ui.allocate_rect(rect, Sense::drag());
                if response.hovered() || response.dragged() {
                    ctx.set_cursor_icon(cursor);
                }
                if response.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
                }
            });
    }
}

/// The launcher's logo as the window icon: made square, so it isn't stretched.
pub fn icon() -> IconData {
    const SIDE: u32 = 256;
    let logo = image::load_from_memory(include_bytes!("../../assets/leek-logo.png"))
        .expect("a bundled picture")
        .into_rgba8();
    let side = logo.width().max(logo.height());
    let mut square = image::RgbaImage::new(side, side);
    image::imageops::overlay(
        &mut square,
        &logo,
        ((side - logo.width()) / 2).into(),
        ((side - logo.height()) / 2).into(),
    );
    let small = image::imageops::resize(&square, SIDE, SIDE, image::imageops::FilterType::Lanczos3);
    IconData {
        rgba: small.into_raw(),
        width: SIDE,
        height: SIDE,
    }
}
