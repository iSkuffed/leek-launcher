//! Run History: one row per run, and two runs side by side.

use super::{
    Action, App, MenuRow,
    sorting::RUNTIMES,
};
use crate::style::{self, Control, Event, shown};
use eframe::egui::{self, RichText, Sense, vec2};
use launcher::history::{self, Outcome, Run};

pub(super) fn length(seconds: u64) -> String {
    match (seconds / 3600, seconds / 60 % 60) {
        (0, 0) => format!("{seconds} sec"),
        (0, minutes) => format!("{minutes} min"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

pub(super) fn result(outcome: Outcome) -> String {
    match outcome {
        Outcome::Clean => "Clean Exit".to_owned(),
        Outcome::Crashed(code) => format!("Crashed (Code {code})"),
        Outcome::DidNotStart => "Did Not Start".to_owned(),
        Outcome::Stopped => "Stopped".to_owned(),
    }
}

fn rate(fps: Option<f32>) -> String {
    fps.map_or("Not Measured".to_owned(), |fps| format!("{fps:.1} FPS"))
}

/// The figures of a run, each with what it means.
fn facts(run: &Run) -> [(&'static str, String, &'static str); 5] {
    [
        (
            "Result",
            result(run.outcome),
            "Clean Exit: the game closed normally. Crashed: it ended with an error code. Did Not Start: the launch script failed before the game opened. Stopped: it ended without saying how.",
        ),
        (
            "Length",
            length(run.seconds),
            "From pressing Play to the game closing.",
        ),
        (
            "Average FPS",
            rate(run.fps),
            "Frames a second in gameplay. Menus and loading screens are not counted.",
        ),
        (
            "Slowest 1% FPS",
            rate(run.low_fps),
            "The frame rate of the slowest 1 in 100 frames. Lower than the average means stutter.",
        ),
        (
            "Measured",
            length(run.gameplay_seconds),
            "How much gameplay the frame rates were measured over.",
        ),
    ]
}

fn setting_name(name: &str) -> String {
    style::title_case(&name.replace('_', " "))
}

fn setting_value(run: &Run, name: &str) -> String {
    run.settings
        .get(name)
        .map_or("Game Chooses".to_owned(), |v| shown(v))
}

/// Whether a run ended the way the filter asks (an index into `RESULTS`).
fn ended_as(run: &Run, result: usize) -> bool {
    match (result, run.outcome) {
        (0, _) | (1, Outcome::Clean) | (2, Outcome::Crashed(_)) | (3, Outcome::DidNotStart) | (4, Outcome::Stopped) => true,
        _ => false,
    }
}

impl App {
    /// The runs the filters let through, in the order chosen.
    pub(super) fn shown_runs(&self) -> Vec<&Run> {
        let query = self.view.text.trim().to_lowercase();
        let runtime = (self.view.runtime > 0).then(|| RUNTIMES[self.view.runtime]);
        let mut runs: Vec<&Run> = self
            .runs
            .iter()
            .filter(|run| ended_as(run, self.view.result))
            .filter(|run| runtime.is_none_or(|name| run.settings.get("runtime").is_some_and(|r| r == name)))
            .filter(|run| query.is_empty() || run.build.to_lowercase().contains(&query))
            .collect();
        if let Some((by, biggest_first)) = self.view.sort {
            let figure = |run: &Run| match by {
                0 => Some(run.started as f64),
                1 => run.fps.map(f64::from),
                2 => run.low_fps.map(f64::from),
                _ => Some(run.seconds as f64),
            };
            runs.sort_by(|a, b| match (figure(a), figure(b)) {
                (None, None) => b.started.cmp(&a.started),
                // a run without the figure goes last either way
                (None, _) => std::cmp::Ordering::Greater,
                (_, None) => std::cmp::Ordering::Less,
                (Some(x), Some(y)) if biggest_first => y.total_cmp(&x),
                (Some(x), Some(y)) => x.total_cmp(&y),
            });
        }
        runs
    }

    pub(super) fn history_rows(&self) -> Vec<MenuRow> {
        // the Graph tab has no rows
        if self.tab == 1 {
            return Vec::new();
        }
        let now = history::now();
        self.shown_runs()
            .into_iter()
            .map(|run| {
                let pinned = self.pinned == Some(run.started);
                let action = match self.pinned {
                    None => "PIN",
                    Some(_) if pinned => "UNPIN",
                    Some(_) => "VIEW",
                };
                // how it ended goes first, so a narrow row never cuts it off
                let mut summary = Vec::new();
                match run.outcome {
                    Outcome::Clean => {}
                    Outcome::Crashed(_) => summary.push("Crashed".to_owned()),
                    other => summary.push(result(other)),
                }
                summary.extend(run.fps.map(|fps| format!("{fps:.0} FPS")));
                summary.push(length(run.seconds));
                let mark = if pinned { "Pinned: " } else { "" };
                MenuRow {
                    action: Action::Run(run.started),
                    label: history::when(run.started, now),
                    control: Control::Button {
                        value: format!("{mark}{}", summary.join(", ")),
                        action: action.to_owned(),
                    },
                    about: String::new(),
                    warning: None,
                    flag: false,
                    footnote: String::new(),
                    can_reset: self.pinned.is_some(),
                    lock: None,
                    group: None,
                }
            })
            .collect()
    }

    /// The first pick pins a run; the others are then shown beside it.
    pub(super) fn change_run(&mut self, started: u64, event: Event) {
        match event {
            Event::Activate if self.pinned.is_none() => self.pinned = Some(started),
            Event::Activate if self.pinned == Some(started) => self.pinned = None,
            Event::Reset => self.pinned = None,
            _ => {}
        }
    }

    /// Today against every run, and how often runs crash.
    pub(super) fn history_summary(&self, ui: &mut egui::Ui) {
        let now = history::now();
        let today: Vec<&Run> = self
            .runs
            .iter()
            .filter(|r| history::same_day(r.started, now))
            .collect();
        let crashed = self
            .runs
            .iter()
            .filter(|r| matches!(r.outcome, Outcome::Crashed(_)))
            .count();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 28.0;
            let count = |n: usize| {
                if n == 1 {
                    "1 run".to_owned()
                } else {
                    format!("{n} runs")
                }
            };
            let fact = |ui: &mut egui::Ui, name: &str, value: String| {
                ui.label(RichText::new(format!("{name}: {value}")).size(15.0));
            };
            fact(
                ui,
                "Today",
                format!(
                    "{} over {}",
                    rate(history::average_fps(today.iter().copied())),
                    count(today.len())
                ),
            );
            fact(
                ui,
                "All Time",
                format!(
                    "{} over {}",
                    rate(history::average_fps(&self.runs)),
                    count(self.runs.len())
                ),
            );
            fact(
                ui,
                "Crashed",
                format!(
                    "{crashed} of {} ({:.0}%)",
                    count(self.runs.len()),
                    crashed as f32 * 100.0 / self.runs.len().max(1) as f32
                ),
            );
        });
        ui.add_space(8.0);
    }

    /// The selected run, beside the pinned one when that is another.
    pub(super) fn history_detail(&self, ui: &mut egui::Ui) {
        let shown = self.shown_runs();
        let Some(run) = shown.get(self.selected).copied() else {
            return;
        };
        let pinned = self
            .pinned
            .filter(|at| *at != run.started)
            .and_then(|at| self.runs.iter().find(|r| r.started == at));
        let now = history::now();
        egui::ScrollArea::vertical()
            .id_salt("run-detail")
            .auto_shrink(false)
            .show(ui, |ui| {
                ui.label(RichText::new(history::when(run.started, now).to_uppercase()).font(style::head(30.0)));
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::PINK);
                ui.add_space(8.0);
                let hint = if self.pinned.is_none() {
                    "Pin a run to compare others against it."
                } else if pinned.is_none() {
                    "This run is pinned. Pick another to see them side by side."
                } else {
                    "Left is the pinned run, right is this one. Only settings that differ are listed."
                };
                ui.add(egui::Label::new(RichText::new(hint).size(12.5).color(style::DIM)).wrap());
                ui.add_space(8.0);

                let columns: Vec<&Run> = pinned.into_iter().chain([run]).collect();
                const NAMES: f32 = 130.0;
                let width = (ui.available_width() - NAMES) / columns.len() as f32 - 10.0;
                let cell = |ui: &mut egui::Ui, text: String, color: egui::Color32, width: f32| {
                    ui.scope(|ui| {
                        ui.set_max_width(width);
                        // egui shows the whole text on hover when this is cut off
                        ui.add(egui::Label::new(RichText::new(text).size(13.5).color(color)).truncate());
                    });
                };
                egui::Grid::new("run-figures")
                    .spacing(vec2(10.0, 5.0))
                    .show(ui, |ui| {
                        if pinned.is_some() {
                            ui.label("");
                            for column in &columns {
                                cell(ui, history::when(column.started, now), style::PINK, width);
                            }
                            ui.end_row();
                        }
                        let figures: Vec<_> = columns.iter().map(|r| facts(r)).collect();
                        for (row, (name, _, meaning)) in figures[0].iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(*name).size(13.0).color(style::DIM));
                                let (at, _) =
                                    ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                                let id = ui.id().with(("help", *name));
                                style::help(ui, at.center(), id, meaning, style::DIM);
                            });
                            for figure in &figures {
                                cell(ui, figure[row].1.clone(), style::TEXT, width);
                            }
                            ui.end_row();
                        }
                        ui.label(RichText::new("Build").size(13.0).color(style::DIM));
                        for column in &columns {
                            cell(ui, column.build.clone(), style::TEXT, width);
                        }
                        ui.end_row();
                    });

                ui.add_space(12.0);
                ui.label(
                    RichText::new(if pinned.is_some() { "SETTINGS THAT DIFFER" } else { "SETTINGS" })
                        .font(style::head(20.0)),
                );
                let mut names: Vec<&String> = columns.iter().flat_map(|r| r.settings.keys()).collect();
                names.sort();
                names.dedup();
                names.retain(|name| {
                    pinned.is_none_or(|p| p.settings.get(*name) != run.settings.get(*name))
                });
                if names.is_empty() {
                    ui.label("None.");
                }
                egui::Grid::new("run-settings")
                    .spacing(vec2(10.0, 4.0))
                    .show(ui, |ui| {
                        for name in names {
                            cell(ui, setting_name(name), style::DIM, NAMES);
                            for column in &columns {
                                cell(ui, setting_value(column, name), style::TEXT, width);
                            }
                            ui.end_row();
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_read_in_words() {
        assert_eq!(length(45), "45 sec");
        assert_eq!(length(2700), "45 min");
        assert_eq!(length(3900), "1 h 5 min");
    }
}
