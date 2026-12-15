//! The haze behind the pages, after the game's pause screen: the backdrop
//! blurred, with large colours drifting over it and a little film grain. It
//! is one GLSL shader (`haze.glsl`) drawn through a paint callback; the blur
//! is done once, on the CPU, at startup. The palms stay as soft shapes in it.
//!
//! It costs the GPU a few percent, so it stops (one still frame, no repaints
//! of its own) while the window is hidden or unfocused: playing the game means
//! the game has focus, so the haze is still then.

use crate::style;
use eframe::{
    egui::{self, ColorImage, PaintCallback, Painter, Rect, TextureHandle, TextureOptions},
    egui_glow::CallbackFn,
    glow::{self, HasContext},
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// The picture is blurred at this width, then stretched, which is faster and
/// softer than blurring it whole.
const BLUR_WIDTH: u32 = 320;
/// The blur's radius (sigma) in pixels of that small picture.
const BLUR_SIGMA: f32 = 1.6;
/// The sigma of the wide blur the palms are told apart from.
const WIDE_SIGMA: f32 = 14.0;
/// How strongly a palm's darkness against its surroundings is read.
const DETAIL_GAIN: f32 = 3.0;
/// How much the haze's light is held back over the palms: 0 none, 1 fully.
const PALMS_SHOW: f32 = 0.85;
/// How much of the picture's light is kept under the haze.
const DIM: f32 = 0.95;
/// Above 1 darkens the picture's shadows more than its lights, so the palms stand out.
const CONTRAST: f32 = 3.2;
/// The red and blue copies are this far apart, in picture widths.
const FRINGE: f32 = 0.004;
/// Film grain, as a share of full brightness.
const GRAIN: f32 = 0.035;
/// Darkening towards the corners.
const VIGNETTE: f32 = 0.55;
/// Repaints per second while it moves.
const FPS: u64 = 30;
/// Seconds in the ordinary pace; the periods below are in these.
const SPEED: f32 = 2.4;
/// How far the haze's shapes ripple and bend, in shares of the height.
const WARP: f32 = 0.06;
/// The drifting mist over everything: how bright, and its colour.
const MIST: f32 = 0.16;
const MIST_COLOR: [f32; 3] = [0.85, 0.45, 1.0];

struct Blob {
    color: [f32; 3],
    /// Where it rests and how far it wanders, as shares of the width and height.
    home: [f32; 2],
    sway: [f32; 2],
    /// Seconds for one round, across and up.
    period: [f32; 2],
    phase: f32,
    /// Share of the height; how much light it gives.
    radius: f32,
    strength: f32,
}

const MAGENTA: [f32; 3] = [1.0, 0.16, 0.72];
const PINK: [f32; 3] = [1.0, 0.30, 0.55];
const VIOLET: [f32; 3] = [0.55, 0.22, 1.0];
const BLUE: [f32; 3] = [0.05, 0.20, 1.0];
const PEACH: [f32; 3] = [1.0, 0.55, 0.30];

const BLOBS: [Blob; 6] = [
    Blob {
        color: MAGENTA,
        home: [0.20, 0.14],
        sway: [0.24, 0.15],
        period: [47.0, 61.0],
        phase: 0.0,
        radius: 0.55,
        strength: 0.53,
    },
    Blob {
        color: BLUE,
        home: [0.35, 0.78],
        sway: [0.27, 0.18],
        period: [53.0, 41.0],
        phase: 2.0,
        radius: 0.55,
        strength: 0.80,
    },
    Blob {
        color: VIOLET,
        home: [0.55, 0.45],
        sway: [0.30, 0.24],
        period: [67.0, 43.0],
        phase: 4.1,
        radius: 0.60,
        strength: 0.40,
    },
    Blob {
        color: PINK,
        home: [0.88, 0.12],
        sway: [0.15, 0.18],
        period: [59.0, 71.0],
        phase: 1.2,
        radius: 0.45,
        strength: 0.37,
    },
    Blob {
        color: PEACH,
        home: [0.80, 0.72],
        sway: [0.18, 0.12],
        period: [73.0, 57.0],
        phase: 5.3,
        radius: 0.40,
        strength: 0.31,
    },
    Blob {
        color: BLUE,
        home: [0.85, 0.50],
        sway: [0.15, 0.27],
        period: [49.0, 79.0],
        phase: 3.3,
        radius: 0.40,
        strength: 0.28,
    },
];

const VERTEX: &str = "
out vec2 v_uv;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    v_uv = vec2(p.x, 1.0 - p.y);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

pub struct Haze {
    gl: Option<Shader>,
    /// The sharp picture, kept only when the shader could not be made.
    plain: Option<TextureHandle>,
    /// The picture's size, which decides the part of it shown.
    size: egui::Vec2,
    blurred: TextureHandle,
    /// Seconds of motion so far; it only counts while the haze moves.
    clock: f32,
    last: Option<Instant>,
}

struct Shader {
    program: glow::Program,
    vao: glow::VertexArray,
}

impl Haze {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let file = include_bytes!("../../assets/background.jpg");
        let picture = image::load_from_memory(file)
            .expect("a bundled picture")
            .into_rgba8();
        let full = egui::vec2(picture.width() as f32, picture.height() as f32);
        let height = picture.height() * BLUR_WIDTH / picture.width();
        let small = image::imageops::resize(
            &picture,
            BLUR_WIDTH,
            height,
            image::imageops::FilterType::Triangle,
        );
        let mut blurred = image::imageops::blur(&small, BLUR_SIGMA);
        // the alpha holds where the palms are: what is darker than the sky around it
        let wide = image::imageops::blur(&small, WIDE_SIGMA);
        for (pixel, around) in blurred.pixels_mut().zip(wide.pixels()) {
            let luma = |p: &image::Rgba<u8>| {
                (p[0] as f32 * 0.3 + p[1] as f32 * 0.59 + p[2] as f32 * 0.11) / 255.0
            };
            let detail = 0.5 + (luma(pixel) - luma(around)) * DETAIL_GAIN;
            pixel[3] = (detail.clamp(0.0, 1.0) * 255.0) as u8;
        }
        let size = [blurred.width() as usize, blurred.height() as usize];
        let blurred = cc.egui_ctx.load_texture(
            "backdrop-blurred",
            // premultiplied, so that the alpha is left alone
            ColorImage::from_rgba_premultiplied(size, &blurred),
            TextureOptions::LINEAR,
        );
        let gl = cc.gl.as_ref().and_then(|gl| match Shader::new(gl) {
            Ok(shader) => Some(shader),
            Err(why) => {
                eprintln!("the haze is off, the plain picture stays: {why}");
                None
            }
        });
        let plain = gl.is_none().then(|| style::backdrop(&cc.egui_ctx));
        Self {
            gl,
            plain,
            size: full,
            blurred,
            clock: 0.0,
            last: None,
        }
    }

    /// Whether to keep moving, and so repaint ~30 times a second.
    pub fn animating(ctx: &egui::Context) -> bool {
        let (minimized, focused) = ctx.input(|i| (i.viewport().minimized == Some(true), i.focused));
        !minimized && focused
    }

    pub fn frame_time() -> Duration {
        Duration::from_millis(1000 / FPS)
    }

    /// Paints it over `rect`; `moving` advances the clock, else it holds still.
    pub fn paint(&mut self, painter: &Painter, rect: Rect, moving: bool) {
        let now = Instant::now();
        if moving && let Some(last) = self.last {
            self.clock += (now - last).as_secs_f32().min(0.25) * SPEED;
        }
        // after a pause the next step is from now, not from the last frame
        self.last = moving.then_some(now);
        let Some(shader) = &self.gl else {
            if let Some(picture) = &self.plain {
                style::sky(painter, rect, picture);
            }
            return;
        };
        let uv = style::sky_uv(rect, self.size);
        let params = Params {
            uv: [uv.min.x, uv.min.y, uv.max.x, uv.max.y],
            aspect: rect.width() / rect.height(),
            blobs: BLOBS.each_ref().map(|b| b.at(self.clock)),
            colors: BLOBS.each_ref().map(|b| b.color),
            time: self.clock,
            seed: if moving {
                (self.clock * FPS as f32).floor() % 97.0 * 0.0173
            } else {
                0.0
            },
        };
        let (program, vao, texture) = (shader.program, shader.vao, self.blurred.id());
        let callback = CallbackFn::new(move |_, painter| {
            if let Some(texture) = painter.texture(texture) {
                params.draw(painter.gl(), program, vao, texture);
            }
        });
        painter.add(PaintCallback {
            rect,
            callback: Arc::new(callback),
        });
    }
}

impl Blob {
    /// x, y, radius, strength at `t` seconds.
    fn at(&self, t: f32) -> [f32; 4] {
        let tau = std::f32::consts::TAU;
        let x = self.home[0] + self.sway[0] * (tau * t / self.period[0] + self.phase).sin();
        let y = self.home[1] + self.sway[1] * (tau * t / self.period[1] + self.phase * 1.7).cos();
        [x, y, self.radius, self.strength]
    }
}

struct Params {
    uv: [f32; 4],
    aspect: f32,
    blobs: [[f32; 4]; 6],
    colors: [[f32; 3]; 6],
    seed: f32,
    time: f32,
}

impl Params {
    fn draw(
        &self,
        gl: &Arc<glow::Context>,
        program: glow::Program,
        vao: glow::VertexArray,
        texture: glow::Texture,
    ) {
        // SAFETY: plain GL calls on the context the program was made on; egui
        // restores its own state after a callback.
        unsafe {
            gl.use_program(Some(program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            let at = |name| gl.get_uniform_location(program, name);
            gl.uniform_1_i32(at("u_picture").as_ref(), 0);
            gl.uniform_4_f32_slice(at("u_uv").as_ref(), &self.uv);
            gl.uniform_1_f32(at("u_aspect").as_ref(), self.aspect);
            gl.uniform_4_f32_slice(at("u_blob").as_ref(), self.blobs.as_flattened());
            gl.uniform_3_f32_slice(at("u_color").as_ref(), self.colors.as_flattened());
            gl.uniform_1_f32(at("u_dim").as_ref(), DIM);
            gl.uniform_1_f32(at("u_contrast").as_ref(), CONTRAST);
            gl.uniform_1_f32(at("u_palms").as_ref(), PALMS_SHOW);
            gl.uniform_1_f32(at("u_fringe").as_ref(), FRINGE);
            gl.uniform_1_f32(at("u_grain").as_ref(), GRAIN);
            gl.uniform_1_f32(at("u_seed").as_ref(), self.seed);
            gl.uniform_1_f32(at("u_vignette").as_ref(), VIGNETTE);
            gl.uniform_1_f32(at("u_time").as_ref(), self.time);
            gl.uniform_1_f32(at("u_warp").as_ref(), WARP);
            gl.uniform_1_f32(at("u_mist").as_ref(), MIST);
            gl.uniform_3_f32_slice(at("u_mist_color").as_ref(), &MIST_COLOR);
            gl.disable(glow::BLEND);
            gl.bind_vertex_array(Some(vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.enable(glow::BLEND);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}

impl Shader {
    fn new(gl: &Arc<glow::Context>) -> Result<Self, String> {
        let header = if gl.version().is_embedded {
            "#version 300 es\nprecision highp float;\n"
        } else {
            "#version 330 core\n"
        };
        let vertex = format!("{header}{VERTEX}");
        let fragment = format!(
            "{header}in vec2 v_uv;\nout vec4 o_color;\n{}",
            include_str!("haze.glsl")
        );
        // SAFETY: plain GL calls; everything made here is deleted on failure.
        unsafe {
            let program = gl.create_program()?;
            let mut shaders = Vec::new();
            for (kind, source) in [
                (glow::VERTEX_SHADER, vertex),
                (glow::FRAGMENT_SHADER, fragment),
            ] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, &source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                shaders.push(shader);
            }
            gl.link_program(program);
            for shader in shaders {
                gl.detach_shader(program, shader);
                gl.delete_shader(shader);
            }
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let vao = gl.create_vertex_array()?;
            Ok(Self { program, vao })
        }
    }
}
