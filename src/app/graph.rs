//! Run History's Graph tab: the frame rates of every run, oldest on the left.

use super::{
    App,
    history::{length, result},
};
use crate::style;
use eframe::egui::{
    self, Align2, Color32, Painter, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2,
};
use launcher::history::{self, Outcome, Run};

/// Told apart by colour-blind readers too, and both readable on the plum.
const AVERAGE: Color32 = style::PINK;
const SLOWEST: Color32 = Color32::from_rgb(42, 159, 214);
const SERIES: [(&str, Color32); 2] = [("Average FPS", AVERAGE), ("Slowest 1% FPS", SLOWEST)];

fn values(run: &Run) -> [Option<f32>; 2] {
    [run.fps, run.low_fps]
}

/// The top of the scale: the fastest run, rounded up to a ten.
fn ceiling(runs: &[Run]) -> f32 {
    let most = runs.iter().flat_map(values).flatten().fold(0.0, f32::max);
    (most / 10.0).ceil().max(3.0) * 10.0
}

fn cross(painter: &Painter, at: Pos2) {
    let stroke = Stroke::new(2.0_f32, style::WARN);
    for side in [vec2(4.0, 4.0), vec2(4.0, -4.0)] {
        painter.line_segment([at - side, at + side], stroke);
    }
}

impl App {
    pub(super) fn history_graph(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (name, color) in SERIES {
                let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 5.0, color);
                ui.label(RichText::new(name).size(13.0));
                ui.add_space(14.0);
            }
            let (mark, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            cross(ui.painter(), mark.center());
            ui.label(RichText::new("Crashed").size(13.0));
            ui.add_space(14.0);
            ui.label(
                RichText::new("Click a run to open it. Runs too short to measure are not drawn.")
                    .size(12.5)
                    .color(style::DIM),
            );
        });
        ui.add_space(6.0);

        let size = vec2(ui.available_width(), ui.available_height().max(200.0));
        let (card, response) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter_at(card);
        painter.rect_filled(card, 4.0, style::PLUM.gamma_multiply(0.92));
        let plot = Rect::from_min_max(card.min + vec2(46.0, 18.0), card.max - vec2(22.0, 46.0));
        // the list is newest first; the graph reads left to right. Each run
        // keeps its place in the list, to open it from here
        let (places, runs): (Vec<usize>, Vec<&Run>) = self
            .runs
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, run)| run.fps.is_some() || matches!(run.outcome, Outcome::Crashed(_)))
            .unzip();
        if runs.is_empty() {
            painter.text(
                plot.center(),
                Align2::CENTER_CENTER,
                "No run has been long enough to measure yet.",
                style::body(14.0),
                style::DIM,
            );
            return;
        }
        let top = ceiling(&self.runs);
        let step = plot.width() / runs.len() as f32;
        let x = |n: usize| plot.left() + step * (n as f32 + 0.5);
        let y = |fps: f32| plot.bottom() - plot.height() * fps / top;
        let font = style::body(11.5);
        for tens in 0..=(top / 10.0) as u32 {
            let fps = tens as f32 * 10.0;
            let line = Stroke::new(1.0_f32, Color32::from_white_alpha(22));
            painter.hline(plot.x_range(), y(fps), line);
            painter.text(
                pos2(plot.left() - 8.0, y(fps)),
                Align2::RIGHT_CENTER,
                format!("{fps:.0}"),
                font.clone(),
                style::DIM,
            );
        }

        // a day's name under its first run, where there is room for it
        let now = history::now();
        let (mut last_day, mut free_from) = (String::new(), 0.0);
        for (n, run) in runs.iter().enumerate() {
            let day = history::day(run.started, now);
            if day != last_day && x(n) >= free_from {
                let at = pos2(x(n), plot.bottom() + 24.0);
                let text = painter.text(at, Align2::LEFT_TOP, &day, font.clone(), style::DIM);
                free_from = text.right() + 8.0;
                last_day = day;
            }
        }

        let pointed = response
            .hover_pos()
            .filter(|at| plot.expand(step.min(20.0)).contains(*at))
            .map(|at| (((at.x - plot.left()) / step) as usize).min(runs.len() - 1));
        if let Some(n) = pointed {
            let line = Stroke::new(1.0_f32, Color32::from_white_alpha(70));
            painter.vline(x(n), plot.y_range(), line);
        }

        for (series, (_, color)) in SERIES.into_iter().enumerate() {
            // a run with nothing measured is passed over, not drawn as zero
            let points: Vec<(usize, Pos2)> = runs
                .iter()
                .enumerate()
                .filter_map(|(n, run)| Some((n, pos2(x(n), y(values(run)[series]?)))))
                .collect();
            painter.add(egui::Shape::line(
                points.iter().map(|p| p.1).collect(),
                Stroke::new(2.0_f32, color),
            ));
            for (n, at) in points {
                let radius = if pointed == Some(n) { 6.0 } else { 4.0 };
                painter.circle(at, radius, color, Stroke::new(2.0_f32, style::PLUM));
            }
        }
        for (n, run) in runs.iter().enumerate() {
            if matches!(run.outcome, Outcome::Crashed(_)) {
                cross(&painter, pos2(x(n), plot.bottom() + 12.0));
            }
        }

        let Some(n) = pointed else {
            return;
        };
        let run = runs[n];
        if response.clicked() {
            self.tab = 0;
            self.selected = places[n];
            self.scroll_to_selected = true;
        }
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(history::when(run.started, now)).size(14.0));
                for ((name, color), fps) in SERIES.into_iter().zip(values(run)) {
                    let fps = fps.map_or("Not Measured".to_owned(), |f| format!("{f:.1}"));
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        ui.label(format!("{name}: {fps}"));
                    });
                }
                ui.label(format!("{}, {}", result(run.outcome), length(run.seconds)));
            });
    }
}
