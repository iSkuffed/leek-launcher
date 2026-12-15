//! The window's own frame: it has no OS titlebar or borders, so this draws
//! the minimize and close buttons, moves the window by its top strip, and
//! resizes it from invisible edges. The window may not be maximized, and it
//! may not grow past a share of the monitor.

use crate::style;
use eframe::egui::{
    self, Area, CursorIcon, IconData, Id, Order, Rect, Sense, Stroke, Ui, ViewportCommand, pos2,
    vec2, viewport::ResizeDirection,
};

/// The largest the window may be, as a share of the monitor.
const MAX_SHARE_OF_MONITOR: f32 = 0.85;
/// The see-through strip above the frame, for the tip of the leek's head.
pub const HEADROOM: f32 = 14.0;
pub const MIN_SIZE: [f32; 2] = [980.0, 620.0 + HEADROOM];
/// The strip along the top that moves the window; the buttons are as tall.
pub const BAR: f32 = 32.0;
pub const BUTTON: egui::Vec2 = vec2(46.0, BAR);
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
        zoom_to_fit(ctx);
        // the frame, without the strip above it
        let mut screen = ctx.content_rect();
        screen.min.y += HEADROOM;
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

/// The window size the layout is drawn for. A larger window zooms the whole
/// UI up evenly (sidebar, text, pictures), by the smaller of the two ratios;
/// a smaller one keeps zoom 1.
pub const DESIGN: egui::Vec2 = vec2(1280.0, 800.0 + HEADROOM);
const MAX_ZOOM: f32 = 3.0;

fn zoom_to_fit(ctx: &egui::Context) {
    // the window in unzoomed points; the rect and its pixels_per_point come
    // from the same frame's input, so a zoom change can't feed back into it
    let (size, ppp, native) = ctx.input(|i| {
        (
            i.content_rect().size(),
            i.pixels_per_point(),
            i.viewport().native_pixels_per_point,
        )
    });
    let Some(native) = native else {
        return;
    };
    let fit = size * ppp / native / DESIGN;
    let zoom = fit.x.min(fit.y).clamp(1.0, MAX_ZOOM);
    if (zoom - ctx.zoom_factor()).abs() > 0.01 {
        ctx.set_zoom_factor(zoom);
    }
}

/// Moves the window while `rect` is dragged. A double-click does nothing.
pub fn drag_handle(ui: &Ui, rect: Rect, id: &str) {
    let response = ui.interact(rect, ui.id().with(id), Sense::drag());
    if response.drag_started_by(egui::PointerButton::Primary) {
        hand_to_compositor(ui.ctx(), ViewportCommand::StartDrag);
    }
}

const RELEASE: &str = "release-after-compositor-grab";

/// Starts a window-manager move or resize. The compositor then owns the
/// pointer and eats the button's release, so egui would think the button is
/// still held and the next click would only end that "drag" (the old
/// needs-a-double-click bug). Skratch had the same bug; this is its fix.
fn hand_to_compositor(ctx: &egui::Context, command: ViewportCommand) {
    ctx.send_viewport_cmd(command);
    ctx.data_mut(|d| d.insert_temp(Id::new(RELEASE), true));
    ctx.request_repaint();
}

/// Call from `App::raw_input_hook`: delivers the release the compositor ate.
pub fn release_after_grab(ctx: &egui::Context, raw: &mut egui::RawInput) {
    if ctx.data_mut(|d| d.remove_temp::<bool>(Id::new(RELEASE))) == Some(true) {
        raw.events.push(egui::Event::PointerButton {
            pos: ctx
                .input(|i| i.pointer.latest_pos())
                .unwrap_or(egui::Pos2::ZERO),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        });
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

/// Resizes from the window's outer pixels, as the OS frame would. It goes by
/// the pointer's position rather than by widgets, so no button or panel on
/// top can hide an edge, and the cursor shows wherever a press would resize.
fn edges(ctx: &egui::Context, screen: Rect) {
    use ResizeDirection::*;
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let corner = EDGE * 2.0;
    // above the frame there is only the leek
    if pos.y < screen.top() {
        return;
    }
    let near = |d: f32, m: f32| d < m;
    let (dl, dr) = (pos.x - screen.left(), screen.right() - pos.x);
    let (dt, db) = (pos.y - screen.top(), screen.bottom() - pos.y);
    // a corner is a little larger than an edge, so it is easy to hit
    let (w, e, n, s) = (
        near(dl, EDGE),
        near(dr, EDGE),
        near(dt, EDGE),
        near(db, EDGE),
    );
    let (cw, ce, cn, cs) = (
        near(dl, corner),
        near(dr, corner),
        near(dt, corner),
        near(db, corner),
    );
    let (direction, cursor) = if (w || n) && cw && cn {
        (NorthWest, CursorIcon::ResizeNorthWest)
    } else if (e || n) && ce && cn {
        (NorthEast, CursorIcon::ResizeNorthEast)
    } else if (w || s) && cw && cs {
        (SouthWest, CursorIcon::ResizeSouthWest)
    } else if (e || s) && ce && cs {
        (SouthEast, CursorIcon::ResizeSouthEast)
    } else if w {
        (West, CursorIcon::ResizeWest)
    } else if e {
        (East, CursorIcon::ResizeEast)
    } else if n {
        (North, CursorIcon::ResizeNorth)
    } else if s {
        (South, CursorIcon::ResizeSouth)
    } else {
        return;
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        hand_to_compositor(ctx, ViewportCommand::BeginResize(direction));
    }
}

/// The window icon: assets/icon.png, already square at 256 px.
pub fn icon() -> IconData {
    let icon = image::load_from_memory(include_bytes!("../../assets/icon.png"))
        .expect("a bundled picture")
        .into_rgba8();
    IconData {
        width: icon.width(),
        height: icon.height(),
        rgba: icon.into_raw(),
    }
}
