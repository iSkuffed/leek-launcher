//! A neon line hugging the game logo, lit all the way round, with magenta and
//! orange orbiting it, after the trailer. The logo's outline is read from the
//! picture once and its glow drawn into textures; each frame only the colours
//! turn.

use eframe::egui::{
    self, Color32, ColorImage, Mesh, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2,
    epaint::Vertex, pos2, vec2,
};

/// The glow is drawn as if the logo were this many texels wide. Everything
/// below that is in texels is a share of that.
const WIDTH: f32 = 480.0;
/// Room for the glow around the logo's picture, in texels.
const MARGIN: f32 = 80.0;
/// How far outside the logo's edge the line sits, in texels.
const GAP: f32 = 5.0;
/// How far the traced outline may stray from the picture's edge, in its pixels.
const STRAY: f32 = 2.0;
/// Seconds for the colours to go once round.
const ROUND: f32 = 8.0;
const MAGENTA: Color32 = Color32::from_rgb(245, 40, 230);
const ORANGE: Color32 = Color32::from_rgb(255, 140, 45);
const VIOLET: Color32 = Color32::from_rgb(110, 60, 255);

pub struct Neon {
    outline: Vec<Pos2>,
    /// The wide glow, the bright line, and the violet rim inside it.
    layers: [TextureHandle; 3],
    /// The textures' area, in shares of the picture's width and height.
    area: Rect,
}

/// A white rounded rectangle as a picture, for a halo round a button.
pub fn plate_picture(width: u32, height: u32, radius: u32) -> Vec<u8> {
    let inside = |x: u32, y: u32| {
        let (cx, cy) = (x.clamp(radius, width - 1 - radius), y.clamp(radius, height - 1 - radius));
        let (dx, dy) = (x.abs_diff(cx), y.abs_diff(cy));
        dx * dx + dy * dy <= radius * radius
    };
    let picture = image::RgbaImage::from_fn(width, height, |x, y| {
        image::Rgba([255, 255, 255, if inside(x, y) { 255 } else { 0 }])
    });
    let mut bytes = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut bytes), image::ImageFormat::Png)
        .expect("a picture in memory");
    bytes
}

/// The logo's edge as a closed polygon, in shares of the picture's width and
/// height, and the picture's height for a width of one.
fn outline(file: &[u8]) -> (Vec<Pos2>, f32) {
    let picture = image::load_from_memory(file)
        .expect("a bundled picture")
        .into_rgba8();
    let (w, h) = picture.dimensions();
    let solid: Vec<bool> = picture.pixels().map(|p| p[3] >= 128).collect();
    let edge = trace(&largest(&solid, w as i32), w as i32);
    let size = vec2(w as f32, h as f32);
    let shares = simplify(&edge, STRAY)
        .into_iter()
        .map(|p| ((p.to_vec2() + Vec2::splat(0.5)) / size).to_pos2())
        .collect();
    (shares, size.y / size.x)
}

/// Only the biggest connected shape, so a stray speck is not traced.
fn largest(solid: &[bool], w: i32) -> Vec<bool> {
    let mut seen = vec![false; solid.len()];
    let mut best = Vec::new();
    for start in 0..solid.len() {
        if !solid[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        let mut shape = vec![start];
        let mut next = 0;
        while let Some(&at) = shape.get(next) {
            next += 1;
            for step in [-1, 1, -w, w] {
                let to = at.wrapping_add_signed(step as isize);
                if to < solid.len() && solid[to] && !seen[to] {
                    seen[to] = true;
                    shape.push(to);
                }
            }
        }
        if shape.len() > best.len() {
            best = shape;
        }
    }
    let mut only = vec![false; solid.len()];
    for at in best {
        only[at] = true;
    }
    only
}

/// The shape's outer edge, walked clockwise keeping the outside on the left.
fn trace(solid: &[bool], w: i32) -> Vec<Pos2> {
    const AROUND: [(i32, i32); 8] = [
        (1, 0),
        (1, 1),
        (0, 1),
        (-1, 1),
        (-1, 0),
        (-1, -1),
        (0, -1),
        (1, -1),
    ];
    let Some(first) = solid.iter().position(|s| *s) else {
        return Vec::new();
    };
    let start = (first as i32 % w, first as i32 / w);
    let filled = |(x, y): (i32, i32)| {
        x >= 0 && y >= 0 && x < w && solid.get((y * w + x) as usize) == Some(&true)
    };
    let (mut at, mut heading) = (start, 0);
    let mut path = Vec::new();
    // the bound only matters for a shape one pixel wide
    while path.len() < solid.len() {
        path.push(pos2(at.0 as f32, at.1 as f32));
        // look from just behind, turning right until there is somewhere to go
        let Some(turn) = (0..8).map(|n| (heading + 6 + n) % 8).find(|&d| {
            let (dx, dy) = AROUND[d];
            filled((at.0 + dx, at.1 + dy))
        }) else {
            break;
        };
        at = (at.0 + AROUND[turn].0, at.1 + AROUND[turn].1);
        heading = turn;
        if at == start {
            break;
        }
    }
    path
}

/// The loop with the points dropped that are within `stray` of a straight line,
/// which keeps its corners sharp (Douglas and Peucker's way).
fn simplify(path: &[Pos2], stray: f32) -> Vec<Pos2> {
    fn run(path: &[Pos2], stray: f32, keep: &mut Vec<Pos2>) {
        let (a, b) = (path[0], path[path.len() - 1]);
        let far = (1..path.len() - 1)
            .map(|i| (to_segment(path[i], a, b), i))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match far {
            Some((off, i)) if off > stray => {
                run(&path[..=i], stray, keep);
                run(&path[i..], stray, keep);
            }
            _ => keep.push(a),
        }
    }
    let Some(&start) = path.first() else {
        return Vec::new();
    };
    // a loop is two runs: out to the point farthest from the start, and back
    let across = (0..path.len())
        .max_by(|&a, &b| {
            (path[a] - start)
                .length_sq()
                .total_cmp(&(path[b] - start).length_sq())
        })
        .unwrap_or(0);
    let back: Vec<Pos2> = path[across..].iter().copied().chain([start]).collect();
    let mut keep = Vec::new();
    run(&path[..=across], stray, &mut keep);
    run(&back, stray, &mut keep);
    keep
}

fn to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(f32::EPSILON)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// For each texel, how far it is from the polygon: below zero inside, and no
/// farther than `MARGIN` either way.
fn distances(polygon: &[Pos2], w: usize, h: usize) -> Vec<f32> {
    let mut far = vec![MARGIN; w * h];
    let n = polygon.len();
    for i in 0..n {
        let (a, b) = (polygon[i], polygon[(i + 1) % n]);
        // only the texels this side can be the nearest one to
        let reach = Rect::from_two_pos(a, b).expand(MARGIN);
        for y in reach.top().max(0.0) as usize..(reach.bottom() as usize + 1).min(h) {
            for x in reach.left().max(0.0) as usize..(reach.right() as usize + 1).min(w) {
                let d = to_segment(pos2(x as f32 + 0.5, y as f32 + 0.5), a, b);
                let at = &mut far[y * w + x];
                *at = at.min(d);
            }
        }
    }
    // inside is between an odd and an even crossing of each row
    for y in 0..h {
        let row = y as f32 + 0.5;
        let mut crossings: Vec<f32> = (0..n)
            .map(|i| (polygon[i], polygon[(i + 1) % n]))
            .filter(|(a, b)| (a.y > row) != (b.y > row))
            .map(|(a, b)| a.x + (row - a.y) / (b.y - a.y) * (b.x - a.x))
            .collect();
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let from = (pair[0].max(0.0) + 0.5) as usize;
            let to = ((pair[1].max(0.0) + 0.5) as usize).min(w);
            for d in &mut far[y * w + from.min(w)..y * w + to] {
                *d = -*d;
            }
        }
    }
    far
}

impl Neon {
    pub fn new(ctx: &egui::Context, file: &[u8]) -> Self {
        let (outline, tall) = outline(file);
        let logo = vec2(WIDTH, WIDTH * tall);
        let size = logo + Vec2::splat(2.0 * MARGIN);
        let (w, h) = (size.x as usize, size.y as usize);
        let polygon: Vec<Pos2> = outline
            .iter()
            .map(|p| pos2(MARGIN, MARGIN) + p.to_vec2() * logo)
            .collect();
        let far = distances(&polygon, w, h);
        // a white picture of how bright each texel is, to be tinted
        let layer = |name: &str, step: usize, light: &dyn Fn(f32) -> f32| {
            let pixels: Vec<Color32> = (0..h)
                .step_by(step)
                .flat_map(|y| (0..w).step_by(step).map(move |x| y * w + x))
                .map(|at| {
                    // measured from the line, outwards
                    let v = (light(far[at] - GAP).clamp(0.0, 1.0) * 255.0) as u8;
                    Color32::from_rgba_premultiplied(v, v, v, v)
                })
                .collect();
            let size = [w.div_ceil(step), h.div_ceil(step)];
            ctx.load_texture(name, ColorImage::new(size, pixels), TextureOptions::LINEAR)
        };
        let bell = |d: f32, wide: f32| (-(d / wide).powi(2)).exp();
        let layers = [
            layer("neon-glow", 2, &|d| {
                // gone before the texture's edge, which is repeated outwards
                let fade = (1.0 - d / (MARGIN - 2.0 * GAP)).clamp(0.0, 1.0);
                if d > 0.0 {
                    (0.6 * (-d / 8.0).exp() + 0.7 * (-d / 36.0).exp()) * fade
                } else {
                    bell(d, 3.0)
                }
            }),
            layer("neon-line", 1, &|d| bell(d, 1.8)),
            layer("neon-rim", 1, &|d| bell(d + 3.5, 2.2)),
        ];
        let share = vec2(MARGIN, MARGIN) / logo;
        let area = Rect::from_min_max(pos2(0.0, 0.0) - share, pos2(1.0, 1.0) + share);
        Self {
            outline,
            layers,
            area,
        }
    }

    /// Draws it around a logo filling `rect`; paint the logo over it. `time`
    /// is in seconds; hold it still and the colours stop.
    pub fn paint(&self, painter: &Painter, rect: Rect, time: f64) {
        painter.extend(self.shapes(rect, time, 1.0));
    }

    /// The same, as shapes to place where they are wanted, `strength` of full
    /// from 0 to 1 so it can fade in and out.
    pub fn shapes(&self, rect: Rect, time: f64, strength: f32) -> Vec<egui::Shape> {
        let mut shapes = Vec::new();
        let at = |p: Pos2| rect.min + p.to_vec2() * rect.size();
        let area = Rect::from_min_max(at(self.area.min), at(self.area.max));
        let turned = (time / ROUND as f64).fract() as f32 * std::f32::consts::TAU;
        let middle = rect.center();
        // two lobes of each colour, opposite each other: orange starts upper
        // right and lower left, magenta upper left and lower right
        let orange = |angle: f32| {
            let t = 0.5 + 0.5 * (2.0 * (angle + std::f32::consts::FRAC_PI_4 - turned)).cos();
            t * t * (3.0 - 2.0 * t)
        };
        let hue = |angle: f32| MAGENTA.lerp_to_gamma(ORANGE, orange(angle));
        // a fan of slices about the middle, so the colour goes by direction
        let mut fan = |texture: &TextureHandle, color: &dyn Fn(f32) -> Color32| {
            const SLICES: u32 = 72;
            let mut mesh = Mesh::with_texture(texture.id());
            let vertex = |pos: Pos2, color: Color32| {
                let uv = ((pos - area.min) / area.size()).to_pos2();
                Vertex { pos, uv, color }
            };
            let slice = std::f32::consts::TAU / SLICES as f32;
            let out = |angle: f32| middle + Vec2::angled(angle) * area.size().length();
            // each slice has its own middle, in its own colour: a shared one
            // would fade every colour out towards it
            for i in 0..SLICES {
                let angle = i as f32 * slice;
                mesh.vertices.extend([
                    vertex(middle, color(angle + 0.5 * slice)),
                    vertex(out(angle), color(angle)),
                    vertex(out(angle + slice), color(angle + slice)),
                ]);
                mesh.add_triangle(3 * i, 3 * i + 1, 3 * i + 2);
            }
            shapes.push(egui::Shape::mesh(mesh));
        };
        // part see-through, part added light
        let see = |c: Color32, alpha: u8| {
            Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), alpha).gamma_multiply(strength)
        };
        // the sky is darkened round the logo first, so the colours read
        fan(&self.layers[0], &|_| Color32::from_black_alpha(190).gamma_multiply(strength));
        fan(&self.layers[0], &|angle| see(hue(angle), 150));
        fan(&self.layers[2], &|_| see(VIOLET, 60));
        fan(&self.layers[1], &|angle| {
            see(hue(angle).lerp_to_gamma(Color32::WHITE, 0.45), 230)
        });
        // a star on the two far corners as magenta goes by
        let size = rect.height() / 270.0;
        let corner = |way: f32| {
            self.outline
                .iter()
                .map(|&p| at(p))
                .max_by(|a, b| (way * (a.x + a.y)).total_cmp(&(way * (b.x + b.y))))
        };
        for spot in [corner(-1.0), corner(1.0)].into_iter().flatten() {
            // out to the line from the logo's edge
            let spot = spot + (spot - middle).normalized() * GAP * rect.width() / WIDTH;
            let angle = (spot - middle).angle();
            let shine = (1.0 - orange(angle)).powi(4);
            let white = hue(angle).lerp_to_gamma(Color32::WHITE, 0.6);
            let light = white.gamma_multiply(shine * strength).additive();
            shapes.push(star(spot, vec2(44.0, 1.6) * size, light));
            shapes.push(star(spot, vec2(7.0, 7.0) * size, light));
        }
        shapes
    }
}

/// A diamond of light, fading from its middle to its four points.
fn star(at: Pos2, half: Vec2, color: Color32) -> egui::Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(at, color);
    for way in [
        vec2(1.0, 0.0),
        vec2(0.0, 1.0),
        vec2(-1.0, 0.0),
        vec2(0.0, -1.0),
    ] {
        mesh.colored_vertex(at + way * half, Color32::TRANSPARENT);
    }
    for i in 0..4 {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 4);
    }
    egui::Shape::mesh(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_goes_once_around_the_logo() {
        for choice in [
            launcher::config::PlayLogo::GrandTheftAutoVi,
            launcher::config::PlayLogo::ClaudeTheftAuto,
        ] {
            let (path, _) = outline(crate::style::game_logo_file(choice));
            assert!((8..600).contains(&path.len()), "{}", path.len());
            // it reaches round all four sides, not just one letter
            let around = path.iter().fold(Rect::NOTHING, |mut r, p| {
                r.extend_with(*p);
                r
            });
            assert!(around.width() > 0.8 && around.height() > 0.85, "{around:?}");
        }
    }

    #[test]
    fn distances_are_below_zero_only_inside() {
        let square = [
            pos2(10.0, 10.0),
            pos2(30.0, 10.0),
            pos2(30.0, 30.0),
            pos2(10.0, 30.0),
        ];
        let far = distances(&square, 40, 40);
        let at = |x: usize, y: usize| far[y * 40 + x];
        assert_eq!(at(20, 20), -9.5);
        assert_eq!(at(35, 20), 5.5);
        assert!(at(10, 20) < 0.0 && at(9, 20) > 0.0);
    }
}
