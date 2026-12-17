//! The look: a plum sidebar, a purple evening sky with palms, condensed
//! uppercase headings and menu rows like a console game's. Bundled assets: the
//! heading font (Bebas Neue, SIL Open Font License), the backdrop picture
//! (generated with ChatGPT) and the author's parody logo.

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, CursorIcon, FontData, FontDefinitions,
    FontFamily, FontId, Mesh, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType, pos2, text::LayoutJob,
    text::TextWrapping, vec2,
};
use launcher::{config::PlayLogo, runtime::larp::controls::key_label};

pub const PLUM: Color32 = Color32::from_rgb(34, 16, 42);
pub const INK: Color32 = Color32::from_rgb(36, 17, 44);
pub const PINK: Color32 = Color32::from_rgb(255, 79, 163);
pub const TEXT: Color32 = Color32::from_rgb(244, 238, 246);
pub const DIM: Color32 = Color32::from_rgb(202, 180, 210);
pub const WARN: Color32 = Color32::from_rgb(255, 214, 150);

pub const ROW_HEIGHT: f32 = 40.0;

/// Names written as acronyms (or in their own case) on screen. Only what is
/// shown changes; LARP's files and `config.toml` keep the spelling LARP reads.
const ACRONYMS: [(&str, &str); 41] = [
    // port projects named on the Port Watch page
    ("larpcity", "LarpCity"),
    ("cnf", "CNF"),
    ("oceandrive", "OceanDrive"),
    ("revictory", "ReVIctory"),
    ("jaxe", "JAXE"),
    ("minixs", "MiniXS"),
    ("darlinglucia", "DarlingLucia"),
    ("rdna", "RDNA"),
    ("gb", "GB"),
    ("mb", "MB"),
    ("hud", "HUD"),
    ("dlss", "DLSS"),
    ("nvidia", "NVIDIA"),
    ("amd", "AMD"),
    ("rtx", "RTX"),
    ("gtx", "GTX"),
    ("rx", "RX"),
    ("xt", "XT"),
    ("xtx", "XTX"),
    ("dlaa", "DLAA"),
    ("fsr", "FSR"),
    ("xess", "XeSS"),
    ("vise", "VISE"),
    ("fg", "FG"),
    ("mvfg", "MVFG"),
    ("dittosr", "DittoSR"),
    ("taa", "TAA"),
    ("hdr", "HDR"),
    ("fps", "FPS"),
    ("gpu", "GPU"),
    ("vram", "VRAM"),
    ("larp", "LARP"),
    ("cpu", "CPU"),
    ("nvapi", "NVAPI"),
    ("dxvk", "DXVK"),
    ("vkd3d", "VKD3D"),
    ("api", "API"),
    ("hd", "HD"),
    ("ev", "EV"),
    ("vsync", "VSync"),
    ("gamemode", "GameMode"),
];

/// `text` for the screen: acronyms in capitals, and a capital first letter.
pub fn shown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for chunk in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let end = chunk
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(chunk.len());
        let (word, rest) = chunk.split_at(end);
        match ACRONYMS
            .iter()
            .find(|(lower, _)| lower.eq_ignore_ascii_case(word))
        {
            Some((_, caps)) => out.push_str(caps),
            None => out.push_str(word),
        }
        out.push_str(rest);
    }
    let mut chars = out.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Title Case for short labels and headings, preserving known acronyms.
pub fn title_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut next_word = true;
    for chunk in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
        let end = chunk
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(chunk.len());
        let (word, rest) = chunk.split_at(end);
        if !word.is_empty() {
            if let Some((_, caps)) = ACRONYMS
                .iter()
                .find(|(lower, _)| lower.eq_ignore_ascii_case(word))
            {
                out.push_str(caps);
            } else if next_word {
                let mut chars = word.chars();
                if let Some(first) = chars.next() {
                    out.extend(first.to_uppercase());
                    out.push_str(&chars.as_str().to_lowercase());
                }
            } else {
                out.push_str(word);
            }
        }
        out.push_str(rest);
        // the "s" of "title's" is not a new word
        next_word = !rest.is_empty() && !(matches!(rest, "'" | "’") && !word.is_empty());
    }
    out
}

pub fn head(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("head".into()))
}

pub fn body(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "bebas".into(),
        FontData::from_static(include_bytes!("../assets/fonts/BebasNeue-Regular.ttf")).into(),
    );
    let mut family = vec!["bebas".to_owned()];
    family.extend(fonts.families[&FontFamily::Proportional].clone());
    fonts
        .families
        .insert(FontFamily::Name("head".into()), family);
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut(|style| {
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.hyperlink_color = PINK;
        style.visuals.selection.bg_fill = PINK.gamma_multiply(0.5);
        // nothing on screen is text to select
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = vec2(8.0, 4.0);
    });
}

/// A rectangle shaded from `top` colours to `bottom` colours, left to right
/// through the given stops.
fn shade(painter: &Painter, rect: Rect, stops: &[(f32, Color32, Color32)]) {
    let mut mesh = Mesh::default();
    for (i, &(at, top, bottom)) in stops.iter().enumerate() {
        let x = egui::lerp(rect.left()..=rect.right(), at);
        mesh.colored_vertex(pos2(x, rect.top()), top);
        mesh.colored_vertex(pos2(x, rect.bottom()), bottom);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n + 1, n);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The white bar that fades to the right: the selected row or page.
pub fn highlight(painter: &Painter, rect: Rect) {
    let solid = Color32::WHITE;
    let faded = Color32::from_white_alpha(110);
    shade(
        painter,
        rect,
        &[
            (0.0, solid, solid),
            (0.6, solid, solid),
            (1.0, faded, faded),
        ],
    );
}

fn picture(ctx: &egui::Context, name: &str, file: &[u8], options: TextureOptions) -> TextureHandle {
    let picture = image::load_from_memory(file)
        .expect("a bundled picture")
        .into_rgba8();
    let size = [picture.width() as usize, picture.height() as usize];
    ctx.load_texture(
        name,
        ColorImage::from_rgba_unmultiplied(size, &picture),
        options,
    )
}

/// The picture behind the pages.
pub fn backdrop(ctx: &egui::Context) -> TextureHandle {
    let file = include_bytes!("../assets/background.jpg");
    picture(ctx, "backdrop", file, TextureOptions::LINEAR)
}

/// A logo drawn far smaller than it is, so with mipmaps.
fn logo_picture(ctx: &egui::Context, name: &str, file: &[u8]) -> TextureHandle {
    let options = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    picture(ctx, name, file, options)
}

/// The launcher's own logo, at the top of the sidebar.
pub fn logo(ctx: &egui::Context) -> TextureHandle {
    logo_picture(ctx, "logo", include_bytes!("../assets/leek-logo.png"))
}

/// The author's mark, as in Skratch: white, tinted where it is drawn.
pub fn sk_logo(ctx: &egui::Context) -> TextureHandle {
    logo_picture(ctx, "sk-logo", include_bytes!("../assets/sk-logo.png"))
}

/// The drawn icons: white shapes, tinted where they are drawn.
#[derive(Clone, Copy)]
pub enum Icon {
    Settings,
    Options,
    Controls,
    Install,
    History,
    Logs,
    Watch,
    Help,
    Speaker,
    Muted,
    Search,
}

impl Icon {
    fn file(self) -> &'static [u8] {
        match self {
            Self::Settings => include_bytes!("../assets/icons/settings.png"),
            Self::Options => include_bytes!("../assets/icons/options.png"),
            Self::Controls => include_bytes!("../assets/icons/controls.png"),
            Self::Install => include_bytes!("../assets/icons/install.png"),
            Self::History => include_bytes!("../assets/icons/history.png"),
            Self::Logs => include_bytes!("../assets/icons/logs.png"),
            Self::Watch => include_bytes!("../assets/icons/watch.png"),
            Self::Help => include_bytes!("../assets/icons/help.png"),
            Self::Speaker => include_bytes!("../assets/icons/speaker.png"),
            Self::Muted => include_bytes!("../assets/icons/muted.png"),
            Self::Search => include_bytes!("../assets/icons/search.png"),
        }
    }
}

/// One icon, `size` square around `center`.
pub fn icon(painter: &Painter, icon: Icon, center: Pos2, size: f32, tint: Color32) {
    let ctx = painter.ctx();
    let id = egui::Id::new(("icon", icon as u8));
    // loaded on first use and kept with the context
    let texture = ctx
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let texture = logo_picture(ctx, &format!("icon-{}", icon as u8), icon.file());
            ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
            texture
        });
    let whole = if matches!(icon, Icon::Search) {
        // The supplied icon has transparent margins; frame the magnifying glass.
        Rect::from_min_max(
            pos2(510.0 / 1536.0, 250.0 / 1024.0),
            pos2(1020.0 / 1536.0, 760.0 / 1024.0),
        )
    } else {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
    };
    painter.image(
        texture.id(),
        Rect::from_center_size(center, vec2(size, size)),
        whole,
        tint,
    );
}

/// A question mark whose tooltip is `text`.
pub fn help(ui: &Ui, center: Pos2, id: egui::Id, text: &str, tint: Color32) {
    let rect = Rect::from_center_size(center, vec2(16.0, 16.0));
    let response = ui.interact(rect, id, Sense::hover());
    let size = if response.hovered() { 16.0 } else { 14.0 };
    icon(ui.painter(), Icon::Help, center, size, tint);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, text));
    response.on_hover_text(text);
}

/// The picture file of the logo above the Play button.
pub fn game_logo_file(choice: PlayLogo) -> &'static [u8] {
    match choice {
        PlayLogo::GrandTheftAutoVi => include_bytes!("../assets/gta6-logo.png"),
        PlayLogo::ClaudeTheftAuto => include_bytes!("../assets/game-logo.png"),
    }
}

/// It, above the Play button.
pub fn game_logo(ctx: &egui::Context, choice: PlayLogo) -> TextureHandle {
    logo_picture(ctx, &format!("game-logo-{choice:?}"), game_logo_file(choice))
}

/// Fills `rect` with the picture, cropping the top and left so that the palms
/// in its bottom right corner stay.
pub fn sky(painter: &Painter, rect: Rect, backdrop: &TextureHandle) {
    let uv = sky_uv(rect, backdrop.size_vec2());
    painter.image(backdrop.id(), rect, uv, Color32::WHITE);
}

/// The part of the picture `sky` shows, as texture coordinates.
pub fn sky_uv(rect: Rect, size: egui::Vec2) -> Rect {
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let shown = rect.size() / (size * scale);
    Rect::from_min_max(pos2(1.0 - shown.x, 1.0 - shown.y), pos2(1.0, 1.0))
}

/// One line of text cut off with `…` at `width`.
pub fn line(
    painter: &Painter,
    at: Pos2,
    anchor: Align2,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Rect {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
    let galley = painter.layout_job(job);
    let rect = anchor.anchor_size(at, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

pub enum Control {
    /// Stepped, with the value on the right. `None` is an unknown default.
    Slider {
        index: Option<usize>,
        len: usize,
        /// Index of zero for a negative-to-positive slider.
        zero: Option<usize>,
        text: String,
    },
    /// `‹ value ›`
    Pick(String),
    /// The whole row is the button; `value` says what it is now. Only for a row with nothing to read first; a list row with a details pane uses `Pin` (AGENTS.md rule 13).
    /// A button the mouse must hit on the button itself; a click elsewhere on
    /// the row only selects it. Keys and the pad still press it by selecting.
    Pin {
        value: String,
        action: String,
    },
    Button {
        value: String,
        action: String,
    },
    Info(String),
    /// A button that has nothing to do right now, drawn dimmed. One click only
    /// selects it; a double-click gives `Event::Activate`, to do it anyway.
    /// `why` is its tooltip.
    Greyed {
        value: String,
        action: String,
        why: String,
    },
    /// An action's keys and mouse buttons, as glyphs. The whole row rebinds.
    Keys {
        keys: Vec<u8>,
        /// Those another action listens to as well.
        shared: Vec<u8>,
        listening: bool,
        /// A "+" that adds one more.
        add: bool,
    },
}

pub enum Event {
    Step(i32),
    Set(usize),
    Activate,
    Reset,
}

/// The position of step `index` along a slider with `len` real values.
pub fn fill_part(index: usize, len: usize) -> f32 {
    index as f32 / (len as f32 - 1.0).max(1.0)
}

/// The endpoints of the colored fill. Centered sliders grow from zero;
/// ordinary sliders grow from the left edge.
pub fn fill_range(index: usize, len: usize, zero: Option<usize>) -> (f32, f32) {
    let at = fill_part(index, len);
    zero.map_or_else(
        || {
            let at = if index == 0 {
                if len <= 1 { 1.0 } else { fill_part(1, len) }
            } else {
                at
            };
            (0.0, at)
        },
        |zero| {
            let center = fill_part(zero, len);
            (at.min(center), at.max(center))
        },
    )
}

/// A menu row. `flag` marks a row that has something to say on the right panel.
pub fn row(
    ui: &mut Ui,
    label: &str,
    control: &Control,
    selected: bool,
    flag: bool,
    can_reset: bool,
    lock: Option<&str>,
) -> (Response, Option<Event>) {
    let label = title_case(label);
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click_and_drag());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let greyed = matches!(control, Control::Greyed { .. });
    let response = match control {
        Control::Greyed { why, .. } => response.on_hover_text(why),
        _ => response,
    };
    let painter = ui.painter();
    let (mut ink, mut soft) = if selected { (INK, INK) } else { (TEXT, DIM) };
    if greyed {
        // egui's own disabled look: the same colours, half as strong
        (ink, soft) = (ink.gamma_multiply(0.5), soft.gamma_multiply(0.5));
    }
    if selected {
        highlight(painter, rect);
    } else {
        let alpha = if response.hovered() { 150 } else { 95 };
        painter.rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(34, 16, 42, alpha),
        );
    }
    let middle = rect.center().y;
    let label_width = rect.width() * 0.48 - 24.0;
    let drawn = line(
        painter,
        pos2(rect.left() + 14.0, middle),
        Align2::LEFT_CENTER,
        &label,
        body(16.0),
        ink,
        label_width,
    );
    let mut next = drawn.right() + 12.0;
    if let Some(text) = lock {
        let badge = Rect::from_min_size(pos2(next, middle - 9.0), vec2(44.0, 18.0));
        let response = ui.interact(badge, ui.id().with((&label, "row-lock")), Sense::hover());
        let tint = if selected { INK } else { DIM };
        painter.rect_stroke(
            badge,
            4.0,
            egui::Stroke::new(1.0_f32, tint),
            egui::StrokeKind::Inside,
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            "PRIV",
            body(12.0),
            tint,
        );
        response.on_hover_text(text);
        next += 52.0;
    }
    if flag {
        help(
            ui,
            pos2(next, middle),
            ui.id().with((&label, "row-flag")),
            "This row has a warning or key conflict. Read its notes on the right.",
            if selected { INK } else { PINK },
        );
    }

    let area = Rect::from_min_max(
        pos2(rect.left() + rect.width() * 0.48, rect.top()),
        rect.max - vec2(12.0, 0.0),
    );
    let pointer = response.interact_pointer_pos();
    let mut event = None;
    let names;
    let value = match control {
        Control::Slider {
            index,
            len,
            zero,
            text,
        } => {
            let track = Rect::from_min_max(
                pos2(area.left(), middle - 4.0),
                pos2(area.right() - 84.0, middle + 4.0),
            );
            painter.rect_filled(
                track,
                4.0,
                if selected {
                    Color32::from_black_alpha(45)
                } else {
                    Color32::from_white_alpha(40)
                },
            );
            if let Some(zero) = zero {
                let x = track.left() + track.width() * fill_part(*zero, *len);
                painter.vline(
                    x,
                    track.top() - 2.0..=track.bottom() + 2.0,
                    Stroke::new(1.0_f32, TEXT),
                );
            }
            if let Some(index) = index {
                let (from, to) = fill_range(*index, *len, *zero);
                if from != to {
                    let fill = Rect::from_min_max(
                        pos2(track.left() + track.width() * from, track.top()),
                        pos2(track.left() + track.width() * to, track.bottom()),
                    );
                    painter.rect_filled(fill, 4.0, PINK);
                }
            }
            line(
                painter,
                pos2(area.right(), middle),
                Align2::RIGHT_CENTER,
                text,
                body(15.0),
                ink,
                80.0,
            );
            if (response.clicked() || response.dragged())
                && let Some(p) = pointer
                && p.x >= track.left() - 8.0
                && p.x <= track.right() + 8.0
            {
                let part = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0);
                event = Some(Event::Set((part * (*len as f32 - 1.0)).round() as usize));
            }
            text
        }
        Control::Pick(text) => {
            let left = line(
                painter,
                pos2(area.left() + 8.0, middle),
                Align2::LEFT_CENTER,
                "‹",
                head(30.0),
                soft,
                20.0,
            );
            line(
                painter,
                pos2(area.right() - 8.0, middle),
                Align2::RIGHT_CENTER,
                "›",
                head(30.0),
                soft,
                20.0,
            );
            line(
                painter,
                area.center(),
                Align2::CENTER_CENTER,
                &shown(text),
                body(15.0),
                ink,
                area.width() - 56.0,
            );
            if response.clicked()
                && let Some(p) = pointer
                && p.x >= left.left() - 12.0
            {
                event = Some(Event::Step(if p.x < area.center().x { -1 } else { 1 }));
            }
            text
        }
        Control::Button { value, action }
        | Control::Pin { value, action }
        | Control::Greyed { value, action, .. } => {
            let galley = painter.layout_no_wrap(
                action.clone(),
                head(20.0),
                match (selected, greyed) {
                    (true, false) => TEXT,
                    (false, false) => INK,
                    (true, true) => TEXT.gamma_multiply(0.6),
                    (false, true) => DIM,
                },
            );
            let pill = Align2::RIGHT_CENTER
                .anchor_size(pos2(area.right(), middle), galley.size() + vec2(24.0, 6.0));
            painter.rect_filled(
                pill,
                CornerRadius::same(3),
                match (selected, greyed) {
                    (true, false) => INK,
                    (false, false) => Color32::from_white_alpha(225),
                    (true, true) => INK.gamma_multiply(0.5),
                    (false, true) => Color32::from_white_alpha(70),
                },
            );
            painter.galley(pill.center() - galley.size() / 2.0, galley, INK);
            let room = pill.left() - area.left() - 12.0;
            line(
                painter,
                pos2(area.left() + room / 2.0, middle),
                Align2::CENTER_CENTER,
                value,
                body(13.0),
                soft,
                room,
            );
            if greyed {
                // one click only selects; a double-click is the deliberate way
                if response.double_clicked() {
                    event = Some(Event::Activate);
                }
            } else if response.clicked()
                && (!matches!(control, Control::Pin { .. })
                    || pointer.is_some_and(|p| pill.expand(4.0).contains(p)))
            {
                event = Some(Event::Activate);
            }
            action
        }
        Control::Info(text) => {
            line(
                painter,
                pos2(area.right(), middle),
                Align2::RIGHT_CENTER,
                text,
                body(14.0),
                soft,
                area.width(),
            );
            text
        }
        Control::Keys {
            keys,
            shared,
            listening,
            add,
        } => {
            // room for the "+", so the caps line up whether it shows or not
            let mut right = area.right() - 28.0;
            if *add && (selected || response.hovered()) {
                let plus =
                    Rect::from_center_size(pos2(area.right() - 11.0, middle), vec2(22.0, 22.0));
                let (fill, on) = cap_colors(selected);
                painter.rect_filled(plus, 4.0, fill);
                painter.text(plus.center(), Align2::CENTER_CENTER, "+", body(16.0), on);
                if response.clicked() && pointer.is_some_and(|p| plus.expand(5.0).contains(p)) {
                    event = Some(Event::Step(1));
                }
            }
            if *listening {
                let galley = painter.layout_no_wrap("PRESS A KEY…".to_owned(), head(18.0), INK);
                let cap = Align2::RIGHT_CENTER
                    .anchor_size(pos2(right, middle), galley.size() + vec2(16.0, 4.0));
                painter.rect_filled(cap, 4.0, PINK);
                painter.galley(cap.center() - galley.size() / 2.0, galley, INK);
                right = cap.left() - 6.0;
            } else if keys.is_empty() {
                line(
                    painter,
                    pos2(right, middle),
                    Align2::RIGHT_CENTER,
                    "None",
                    body(13.0),
                    soft,
                    60.0,
                );
            }
            for &vk in keys.iter().rev() {
                if right - area.left() < 30.0 {
                    break;
                }
                let colors = if shared.contains(&vk) {
                    (PINK, INK)
                } else {
                    cap_colors(selected)
                };
                right = binding_cap(painter, pos2(right, middle), vk, colors) - 6.0;
            }
            if !shared.is_empty() {
                let color = if selected { INK } else { PINK };
                let marker = line(
                    painter,
                    pos2(right - 2.0, middle),
                    Align2::RIGHT_CENTER,
                    "shared",
                    body(12.0),
                    color,
                    50.0,
                );
                help(
                    ui,
                    pos2(marker.left() - 10.0, middle),
                    ui.id().with((&label, "shared-key")),
                    "Pink key caps and this label mark a key that is also assigned to another action.",
                    color,
                );
            }
            if response.clicked() && event.is_none() {
                event = Some(Event::Activate);
            }
            names = keys
                .iter()
                .map(|&vk| key_label(vk))
                .collect::<Vec<_>>()
                .join(", ");
            &names
        }
    };
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{label}: {value}")));
    let event = if can_reset && response.secondary_clicked() {
        Some(Event::Reset)
    } else {
        event
    };
    (response, event)
}

/// A key cap's fill and lettering; dark on the selected row's white.
fn cap_colors(selected: bool) -> (Color32, Color32) {
    if selected {
        (INK, TEXT)
    } else {
        (Color32::from_white_alpha(210), INK)
    }
}

/// The glyph for key or mouse button `vk`, ending at `at`. Returns its left edge.
fn binding_cap(painter: &Painter, at: Pos2, vk: u8, (fill, on): (Color32, Color32)) -> f32 {
    // left, right and middle button, then the two on the side
    if matches!(vk, 0x01 | 0x02 | 0x04..=0x06) {
        let side = match vk {
            0x05 => Some("4"),
            0x06 => Some("5"),
            _ => None,
        };
        let width = if side.is_some() { 36.0 } else { 26.0 };
        let cap = Align2::RIGHT_CENTER.anchor_size(at, vec2(width, 22.0));
        painter.rect_filled(cap, 4.0, fill);
        let body_at = pos2(cap.left() + 13.0, cap.center().y);
        let mouse = Rect::from_center_size(body_at, vec2(12.0, 17.0));
        let middle = mouse.top() + 7.0;
        let stroke = Stroke::new(1.3_f32, on);
        painter.rect_stroke(mouse, 6.0, stroke, StrokeKind::Middle);
        painter.hline(mouse.x_range(), middle, stroke);
        painter.vline(body_at.x, mouse.top()..=middle, stroke);
        match vk {
            0x01 | 0x02 => {
                let (from, to, radius) = if vk == 0x01 {
                    (
                        mouse.left(),
                        body_at.x,
                        CornerRadius {
                            nw: 6,
                            ..CornerRadius::ZERO
                        },
                    )
                } else {
                    (
                        body_at.x,
                        mouse.right(),
                        CornerRadius {
                            ne: 6,
                            ..CornerRadius::ZERO
                        },
                    )
                };
                let button = Rect::from_min_max(pos2(from, mouse.top()), pos2(to, middle));
                painter.rect_filled(button, radius, on);
            }
            0x04 => {
                let wheel =
                    Rect::from_center_size(pos2(body_at.x, mouse.top() + 4.0), vec2(4.0, 6.0));
                painter.rect_filled(wheel, 2.0, on);
            }
            _ => {
                // forward sits above back
                let y = if vk == 0x06 {
                    middle - 1.0
                } else {
                    middle + 4.0
                };
                let button = Rect::from_center_size(pos2(mouse.left() - 1.5, y), vec2(3.0, 4.5));
                painter.rect_filled(button, 1.0, on);
            }
        }
        if let Some(number) = side {
            painter.text(
                pos2(cap.right() - 9.0, cap.center().y),
                Align2::CENTER_CENTER,
                number,
                body(12.0),
                on,
            );
        }
        return cap.left();
    }
    let name = match vk {
        0x26 => "⏶".to_owned(),
        0x28 => "⏷".to_owned(),
        0x25 => "⏴".to_owned(),
        0x27 => "⏵".to_owned(),
        _ => key_label(vk),
    };
    let galley = painter.layout_no_wrap(name, body(12.0), on);
    let size = vec2((galley.size().x + 12.0).max(22.0), 22.0);
    let cap = Align2::RIGHT_CENTER.anchor_size(at, size);
    painter.rect_filled(cap, 4.0, fill);
    painter.galley(cap.center() - galley.size() / 2.0, galley, on);
    cap.left()
}

/// The big white button of the front page.
pub fn big_button(ui: &mut Ui, text: &str, width: f32, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 72.0), Sense::click());
    let painter = ui.painter();
    let lit = enabled && (response.hovered() || response.has_focus());
    // after the R* Games Launcher's: a pale plate shading to grey downwards,
    // with a thin line set in from the edge
    let grey = |v: u8| Color32::from_gray(v);
    let (top, bottom, line) = match (enabled, lit) {
        (false, _) => (
            Color32::from_white_alpha(90),
            Color32::from_white_alpha(55),
            Color32::from_black_alpha(60),
        ),
        (true, false) => (grey(250), grey(202), grey(135)),
        (true, true) => (Color32::WHITE, grey(222), grey(120)),
    };
    painter.rect_filled(
        rect.translate(vec2(5.0, 6.0)),
        6.0,
        Color32::from_black_alpha(70),
    );
    plate(painter, rect, 6.0, top, bottom);
    painter.rect_stroke(
        rect.shrink(4.5),
        3.0,
        Stroke::new(1.5_f32, line),
        StrokeKind::Middle,
    );
    if lit {
        painter.rect_stroke(rect, 6.0, Stroke::new(3.0_f32, PINK), StrokeKind::Outside);
    }
    painter.text(rect.center(), Align2::CENTER_CENTER, text, head(40.0), INK);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, text));
    enabled && response.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A rounded rectangle shaded from `top` to `bottom`.
fn plate(painter: &Painter, rect: Rect, radius: f32, top: Color32, bottom: Color32) {
    const STEPS: u32 = 6;
    let shade = |y: f32| top.lerp_to_gamma(bottom, (y - rect.top()) / rect.height());
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), shade(rect.center().y));
    // round each corner in turn, clockwise from the top left
    let inner = rect.shrink(radius);
    let corners = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
    ];
    for (n, corner) in corners.into_iter().enumerate() {
        for step in 0..=STEPS {
            let turn = 2.0 + n as f32 + step as f32 / STEPS as f32;
            let at = corner + radius * egui::Vec2::angled(turn * std::f32::consts::FRAC_PI_2);
            mesh.colored_vertex(at, shade(at.y));
        }
    }
    let points = 4 * (STEPS + 1);
    for i in 0..points {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % points);
    }
    painter.add(egui::Shape::mesh(mesh));
    // smooths the mesh's edge
    let edge = top.lerp_to_gamma(bottom, 0.5);
    painter.rect_stroke(rect, radius, Stroke::new(0.7_f32, edge), StrokeKind::Middle);
}

/// A key cap, for the hints.
pub fn key(ui: &mut Ui, text: &str) -> Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), body(12.0), INK);
    let size = vec2((galley.size().x + 10.0).max(22.0), 20.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    ui.painter()
        .rect_filled(rect, 4.0, Color32::from_white_alpha(210));
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, INK);
    response
}

#[cfg(test)]
mod tests {
    use super::{fill_part, fill_range, shown, title_case};

    #[test]
    fn positions_are_monotonic_and_off_is_separate() {
        let values = [30, 40, 60, 120, 240];
        let positions: Vec<_> = values
            .iter()
            .enumerate()
            .map(|(index, _)| fill_part(index, values.len()))
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(positions[0], 0.0);
        assert_eq!(positions[2], 0.5);
    }

    #[test]
    fn centered_slider_fill_grows_from_zero_in_each_direction() {
        let zero = 2;
        assert_eq!(fill_range(0, 5, Some(zero)), (0.0, 0.5));
        assert_eq!(fill_range(1, 5, Some(zero)), (0.25, 0.5));
        assert_eq!(fill_range(2, 5, Some(zero)), (0.5, 0.5));
        assert_eq!(fill_range(3, 5, Some(zero)), (0.5, 0.75));
        assert_eq!(fill_range(4, 5, Some(zero)), (0.5, 1.0));
        assert_eq!(fill_range(3, 5, None), (0.0, 0.75));
        assert_eq!(fill_range(0, 5, None), (0.0, 0.25));
    }

    #[test]
    fn labels_use_title_case_without_changing_acronyms() {
        assert_eq!(title_case("invert look up / down"), "Invert Look Up / Down");
        assert_eq!(title_case("DLSS preset"), "DLSS Preset");
        assert_eq!(title_case("LARP on rtx 3060"), "LARP On RTX 3060");
        assert_eq!(title_case("vodka on RX 7800 XT"), "Vodka On RX 7800 XT");
    }

    #[test]
    fn acronyms_are_capitals_and_the_rest_is_left_alone() {
        assert_eq!(shown("dlss"), "DLSS");
        assert_eq!(shown("performance"), "Performance");
        assert_eq!(
            shown("fsr, xess and vise (v0.5.2)"),
            "FSR, XeSS and VISE (v0.5.2)"
        );
        assert_eq!(shown("auto (dittosr)"), "Auto (DittoSR)");
        // words that merely contain one, and paths, stay as they are
        assert_eq!(shown("fsrx fg_on"), "Fsrx FG_on");
        assert_eq!(shown("~/Downloads/GPT-Next"), "~/Downloads/GPT-Next");
        assert_eq!(shown(""), "");
        assert_eq!(
            title_case("render scale (title's)"),
            "Render Scale (Title's)"
        );
        assert_eq!(title_case("a 'quoted' word"), "A 'Quoted' Word");
    }
}
