//! The front page: the Play button and what it will start.

use super::{App, Page, short};
use crate::style::{self, shown};
use eframe::egui::{self, Color32, Frame, Margin, RichText, vec2};
use launcher::{
    game,
    runtime::larp::{env, vise},
};
use std::{
    path::PathBuf,
    process::Child,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Task {
    Game,
    Setup,
}

#[derive(Default)]
pub(super) struct Play {
    child: Option<(Task, Child)>,
    /// How the last run ended.
    ended: Option<(Task, String)>,
    /// A `larp.exe` seen on this machine, whoever started it.
    seen: bool,
    looked: Option<Instant>,
    log: Option<PathBuf>,
    tail: String,
}

impl App {
    pub(super) fn game_running(&self) -> bool {
        self.play.seen || matches!(self.play.child, Some((Task::Game, _)))
    }

    /// Once a second: has our script ended, is the game up, what does the log say.
    pub(super) fn watch(&mut self) {
        let play = &mut self.play;
        if play
            .looked
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        play.looked = Some(Instant::now());
        play.seen = self.config.runtime.running();
        if let Some((task, child)) = &mut play.child
            && let Ok(Some(status)) = child.try_wait()
        {
            let how = if status.success() {
                "finished".to_owned()
            } else {
                match status.code() {
                    Some(code) => format!("exited with code {code}"),
                    None => "was killed".to_owned(),
                }
            };
            play.ended = Some((*task, how));
            play.child = None;
        }
        if let Some(log) = &play.log {
            play.tail = game::tail(log, 10);
        }
    }

    /// Why Play cannot start, if it cannot.
    fn blocker(&self) -> Option<&'static str> {
        if !self.has_runtime() {
            Some("Choose or download LARP first.")
        } else if !self.config.game_exe.as_ref().is_some_and(|p| p.is_file()) {
            Some("Choose your game_scarlett_master.exe first.")
        } else {
            None
        }
    }

    fn has_runtime(&self) -> bool {
        let runtime = self.config.runtime;
        self.config
            .entry()
            .dir
            .as_deref()
            .is_some_and(|d| runtime.is_dir(d))
    }

    fn busy(&self) -> bool {
        self.game_running() || self.play.child.is_some() || self.job.is_some()
    }

    pub(super) fn play_or_set_up(&mut self) {
        if self.blocker().is_some() {
            self.go(Page::Install);
        } else if !self.busy() {
            self.start(Task::Game);
        }
    }

    pub(super) fn run_setup(&mut self) {
        if !self.has_runtime() {
            self.message = "Choose or download LARP first.".to_owned();
        } else if !self.busy() {
            self.start(Task::Setup);
            self.go(Page::Play);
        }
    }

    fn start(&mut self, task: Task) {
        let runtime = self.config.runtime;
        // the once-a-second look may be stale
        if runtime.running() {
            self.message = "The game is already running.".to_owned();
            return;
        }
        let entry = self.config.entry();
        let Some(dir) = entry.dir.as_deref() else {
            return;
        };
        let log = self.paths.state.join(match task {
            Task::Game => "play.log",
            Task::Setup => "setup.log",
        });
        let data = self.data_override.as_deref();
        let child = match (task, self.config.game_exe.as_deref()) {
            (Task::Game, Some(exe)) => runtime.play(dir, exe, entry, data, &log),
            (Task::Game, None) => return,
            (Task::Setup, _) => runtime.setup(dir, entry, data, &log),
        };
        match child {
            Ok(child) => {
                self.play.child = Some((task, child));
                self.play.ended = None;
                self.play.log = Some(log);
                self.play.tail.clear();
                self.message.clear();
            }
            Err(error) => self.message = format!("{error:#}"),
        }
    }

    fn status(&self) -> String {
        match (&self.play.child, &self.play.ended) {
            (Some((Task::Game, _)), _) if self.play.seen => "Running.".to_owned(),
            (Some((Task::Game, _)), _) => "Starting…".to_owned(),
            (Some((Task::Setup, _)), _) => "First-time setup is running…".to_owned(),
            (None, _) if self.play.seen => "The game is already running.".to_owned(),
            (None, Some((Task::Game, how))) => format!("The game {how}."),
            (None, Some((Task::Setup, how))) => format!("Setup {how}."),
            (None, None) => self.blocker().unwrap_or("Ready.").to_owned(),
        }
    }

    pub(super) fn front(&mut self, ui: &mut egui::Ui) {
        // a wide window centres the page rather than stretching the card
        const WIDTH: f32 = 1000.0;
        let full = ui.available_size();
        let width = full.x.min(WIDTH);
        let left = (width * 0.44).clamp(300.0, 420.0);
        ui.horizontal_top(|ui| {
            ui.add_space((full.x - width) / 2.0);
            // logo, button and status share one centre line
            ui.allocate_ui_with_layout(
                vec2(left, full.y),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    ui.set_width(left);
                    ui.add_space(full.y * 0.14);
                    let size = self.game_logo.size_vec2();
                    ui.add(
                        egui::Image::new(&self.game_logo)
                            .fit_to_exact_size(size * (left / size.x).min(270.0 / size.y)),
                    );
                    ui.add_space(30.0);
                    let text = match (self.blocker(), self.game_running()) {
                        (_, true) => "RUNNING",
                        (Some(_), _) => "SET UP",
                        _ => "PLAY",
                    };
                    if style::big_button(ui, text, 300.0, !self.busy()) {
                        self.play_or_set_up();
                    }
                    ui.add_space(14.0);
                    ui.label(RichText::new(self.status()).size(15.0));
                },
            );
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_max_width(width - left - 24.0);
                // below the window buttons
                ui.add_space(40.0);
                self.card(ui);
            });
        });
    }

    /// What Play will start, and the script's last lines once it ran.
    fn card(&mut self, ui: &mut egui::Ui) {
        Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 215))
            .corner_radius(4)
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("THIS RUN").font(style::head(28.0)));
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::PINK);
                ui.add_space(8.0);
                let fact = |ui: &mut egui::Ui, name: &str, value: String| {
                    ui.horizontal(|ui| {
                        ui.add_sized([120.0, 18.0], |ui: &mut egui::Ui| {
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.label(RichText::new(name).size(13.0).color(style::DIM))
                            })
                            .inner
                        });
                        ui.add(egui::Label::new(RichText::new(&value).size(14.0)).truncate()).on_hover_text(value);
                    });
                };
                let path = |p: &Option<PathBuf>| p.as_deref().map_or("Not Set".to_owned(), short);
                fact(ui, self.config.runtime.name(), path(&self.config.entry().dir));
                fact(ui, "Game", path(&self.config.game_exe));
                let value = |var: &str| {
                    env::effective(var, &self.config.entry().launch, &self.linux_env, &self.data_home)
                        .map_or("Game Chooses".to_owned(), |(v, _)| v)
                };
                fact(ui, "Upscaler", format!("{}, {}", shown(&value("LARP_UPSCALER")), shown(&value("LARP_UPSCALER_SCALE"))));
                fact(ui, "Frame Generation", shown(&value("LARP_FRAME_GENERATION")));
                let vise_text = match self.vise_state() {
                    Some(vise::State::Installed { enabled, version }) => format!(
                        "{}{}",
                        if enabled { "on" } else { "off" },
                        version.map_or(String::new(), |v| format!(" (v{v})"))
                    ),
                    _ => "Not Installed".to_owned(),
                };
                fact(ui, "VISE", shown(&vise_text));
                if self.linux_env.contains_key("WINEDLLOVERRIDES")
                    && matches!(self.vise_state(), Some(vise::State::Installed { enabled: true, .. }))
                {
                    ui.label(
                        RichText::new("Set the VISE controller override in Launch Options or VISE will not load.")
                            .color(style::WARN),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    match self.vise_button() {
                        Ok(action) => {
                            if ui.button(RichText::new(format!("VISE: {action}")).font(style::head(20.0))).clicked() {
                                self.install_vise();
                            }
                        }
                        Err(why) => {
                            ui.add_enabled(false, egui::Button::new(RichText::new("VISE").font(style::head(20.0))))
                                .on_disabled_hover_text(why);
                        }
                    }
                    if let Some(log) = &self.play.log
                        && ui.button(RichText::new("OPEN LOG").font(style::head(20.0))).clicked()
                        && let Err(error) = std::process::Command::new("xdg-open").arg(log).spawn()
                    {
                        self.message = format!("Could not open the log: {error}");
                    }
                });
                if !self.play.tail.is_empty() {
                    ui.add_space(8.0);
                    for line in self.play.tail.lines() {
                        ui.add(
                            egui::Label::new(RichText::new(line).monospace().size(11.0).color(style::DIM)).truncate(),
                        );
                    }
                }
            });
        // VISE's version is asked for here too, for the button above
        self.fetch_releases(false);
    }
}
