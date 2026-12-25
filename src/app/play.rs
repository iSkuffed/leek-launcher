//! The front page: the Play button and what it will start.

use super::{App, Page, notes};
use crate::style;
use eframe::egui::{self, Color32, Frame, Margin, RichText, vec2};
use launcher::{
    game, history,
    runtime::{
        Runtime,
        larp::{env, vise},
    },
};
use std::{
    path::{Path, PathBuf},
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
    /// The game's launch script ended badly.
    failed: bool,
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
        let game_log = self.game_log();
        let play = &mut self.play;
        play.seen = self.config.runtime.game_up(self.config.game_exe.as_deref());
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
            play.failed |= *task == Task::Game && !status.success();
            play.ended = Some((*task, how));
            play.child = None;
        }
        // a run is over once neither our script nor any game is there; this
        // also files one that outlived an earlier launcher
        let state = &self.paths.state;
        if !play.seen && !matches!(play.child, Some((Task::Game, _))) && history::is_open(state) {
            let script_log = state.join("play.log");
            let logs: Vec<&Path> = [Some(script_log.as_path()), game_log.as_deref()]
                .into_iter()
                .flatten()
                .collect();
            let before: Vec<u64> = self.runs.iter().map(|r| r.started).collect();
            let filed = history::finish(state, &logs, play.failed);
            if let Err(error) = &filed {
                self.message = format!("This run was not recorded: {error}");
            }
            self.runs = history::load(state);
            let new = self.runs.iter().find(|r| !before.contains(&r.started));
            if let (Ok(()), Some(run)) = (filed, new.cloned()) {
                self.run_filed(run);
            }
        }
    }

    /// The game's own log, where the runtime keeps one and has written to it.
    fn game_log(&self) -> Option<PathBuf> {
        let dir = self.config.entry().dir.as_deref()?;
        self.config
            .runtime
            .game_log(dir)
            .filter(|log| log.metadata().is_ok_and(|file| file.len() > 0))
    }

    /// Why Play cannot start, if it cannot.
    fn blocker(&self) -> Option<&'static str> {
        if !self.has_runtime() {
            Some(self.no_runtime())
        } else if !self.config.game_exe.as_ref().is_some_and(|p| p.is_file()) {
            Some("Choose your game_scarlett_master.exe first.")
        } else {
            None
        }
    }

    fn no_runtime(&self) -> &'static str {
        match self.config.runtime {
            Runtime::Larp => "Choose or download LARP first.",
            Runtime::Vodka => "Choose your Vodka folder first.",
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
            self.message = self.no_runtime().to_owned();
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
            (Task::Game, Some(exe)) => {
                self.music.stop();
                runtime.play(dir, exe, entry, data, &log)
            }
            (Task::Game, None) => return,
            (Task::Setup, _) => runtime.setup(dir, entry, data, &log),
        };
        match child {
            Ok(child) => {
                if task == Task::Game
                    && let Err(error) = history::begin(&self.paths.state, &self.open_run())
                {
                    eprintln!("this run will not be recorded: {error}");
                }
                self.play.failed = false;
                self.play.child = Some((task, child));
                self.play.ended = None;
                self.play.log = Some(log);
                self.message.clear();
            }
            Err(error) => self.message = format!("{error:#}"),
        }
    }

    /// What the log will not say about the run that is starting.
    fn open_run(&self) -> history::Open {
        let entry = self.config.entry();
        let yes = |on: bool| if on { "Yes" } else { "No" }.to_owned();
        let proton = env::effective(
            "PROTONPATH",
            &entry.launch,
            &self.linux_env,
            &self.data_home,
            self.config.runtime,
        )
        .and_then(|(path, _)| {
            Some(
                PathBuf::from(path)
                    .file_name()?
                    .to_string_lossy()
                    .into_owned(),
            )
        })
        .unwrap_or_else(|| format!("{} Chooses", self.config.runtime.name()));
        let vise = matches!(
            self.vise_state(),
            Some(vise::State::Installed { enabled: true, .. })
        );
        history::Open {
            started: history::now(),
            settings: [
                ("proton", proton),
                (
                    "gamemode",
                    yes(!entry.no_gamemode && game::on_path("gamemoderun")),
                ),
                ("vise", yes(vise)),
                ("runtime", self.config.runtime.name().to_owned()),
            ]
            .into_iter()
            // Windows has neither
            .filter(|(name, _)| !cfg!(windows) || !matches!(*name, "proton" | "gamemode"))
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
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
        // the logo's glow spills past its column, but not onto the sidebar
        let sky = ui
            .ctx()
            .available_rect()
            .with_min_x(ui.max_rect().left() - 32.0);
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
                    let size = size * (left / size.x).min(270.0 / size.y);
                    let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    // the colours hold still while the game has the machine
                    let time = if self.game_running() {
                        0.0
                    } else {
                        ui.input(|i| i.time)
                    };
                    let mut glow = ui.painter().clone();
                    glow.set_clip_rect(sky);
                    // the button's halo goes under the logo, so it is put here and filled in below
                    let halo = glow.add(egui::Shape::Noop);
                    self.neon.paint(&glow, at, time);
                    egui::Image::new(&self.game_logo).paint_at(ui, at);
                    ui.add_space(30.0);
                    let text = match (self.blocker(), self.game_running()) {
                        (_, true) => "RUNNING",
                        (Some(_), _) => "SET UP",
                        _ => "PLAY",
                    };
                    let keyed = self.side.is_none() && self.by_keys;
                    let (pressed, button, lit) =
                        style::big_button(ui, text, 300.0, !self.busy(), keyed);
                    let strength = ui
                        .ctx()
                        .animate_bool_with_time("play-halo".into(), lit, 0.15);
                    if strength > 0.0 {
                        glow.set(
                            halo,
                            egui::Shape::Vec(self.play_neon.shapes(button, time, strength)),
                        );
                    }
                    if pressed {
                        self.play_or_set_up();
                    }
                    ui.add_space(14.0);
                    ui.label(RichText::new(self.status()).size(15.0));
                    self.recommendation(ui);
                    self.vise_warning(ui);
                },
            );
            ui.add_space(24.0);
            ui.vertical(|ui| {
                ui.set_max_width(width - left - 24.0);
                // below the window buttons
                ui.add_space(40.0);
                // the log's lines can make the two boxes taller than the window
                egui::ScrollArea::vertical()
                    .id_salt("front")
                    .show(ui, |ui| {
                        self.news(ui);
                        ui.add_space(12.0);
                        self.portwatch_news(ui);
                    });
            });
        });
    }

    /// VISE loads only with the controller override set, so say so here.
    fn vise_warning(&self, ui: &mut egui::Ui) {
        if self.linux_env.contains_key("WINEDLLOVERRIDES")
            && matches!(
                self.vise_state(),
                Some(vise::State::Installed { enabled: true, .. })
            )
        {
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(
                        "Set the VISE controller override in Launch Options or VISE will not load.",
                    )
                    .color(style::WARN),
                )
                .wrap(),
            );
        }
    }

    /// One quiet line, only when the shared results of players with this PC's
    /// graphics card clearly favour one runtime.
    fn recommendation(&mut self, ui: &mut egui::Ui) {
        let Some(advice) = self.advice() else {
            return;
        };
        ui.add_space(8.0);
        let why = format!(
            "This comes from runs that other Leek Launcher players chose to share, not from a test of your PC. It is shown only when both runtimes have at least {} shared runs on cards like yours, and one has the higher median FPS and no more crashes.\n\n{}\n\nPick a runtime in the sidebar; the launcher never switches it for you.",
            self.community.as_ref().map_or(0, |c| c.min_runs),
            advice.detail
        );
        ui.label(
            RichText::new("Recommended For Your PC")
                .size(13.0)
                .color(style::DIM),
        )
        .on_hover_text(&why);
        ui.add(egui::Label::new(RichText::new(&advice.line).size(12.5).color(style::DIM)).wrap())
            .on_hover_text(why);
    }

    /// PortWatch VI's latest stories, where the run's details used to be.
    fn portwatch_news(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        boxed(ui, "PORTWATCH NEWS", |ui| {
            match self.watch.as_ref().filter(|r| !r.stories.is_empty()) {
                Some(report) => {
                    for (n, story) in report.stories.iter().enumerate() {
                        if n > 0 {
                            ui.add_space(10.0);
                        }
                        ui.add(
                            egui::Label::new(RichText::new(&story.title).font(style::head(21.0)))
                                .wrap(),
                        );
                        ui.label(
                            RichText::new(format!("{}, {}", story.date, story.tag))
                                .size(12.5)
                                .color(style::DIM),
                        );
                        ui.add(egui::Label::new(RichText::new(&story.summary).size(14.0)).wrap());
                        ui.horizontal_wrapped(|ui| {
                            for (name, link) in &story.sources {
                                if ui
                                    .button(
                                        RichText::new(name.to_uppercase()).font(style::head(16.0)),
                                    )
                                    .on_hover_text(format!("Opens {link} in your browser"))
                                    .clicked()
                                {
                                    open = Some(link.clone());
                                }
                            }
                        });
                    }
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!(
                            "From PortWatch VI ({}). Leek Launcher has no say in what it reports.",
                            launcher::portwatch::URL
                        ))
                        .size(12.0)
                        .color(style::DIM),
                    );
                }
                None => {
                    let why = match (&self.watch_error, self.watching) {
                        (Some(error), _) => error.as_str(),
                        (None, true) => "Reading portwatch.online…",
                        (None, false) => "Nothing is listed on portwatch.online.",
                    };
                    ui.label(RichText::new(why).color(style::DIM));
                }
            }
        });
        if let Some(link) = open
            && let Err(error) = launcher::host::open(&link)
        {
            self.message = format!("Could not open the page: {error}");
        }
    }

    /// The notes of the runtime's newest release, from GitHub.
    fn news(&mut self, ui: &mut egui::Ui) {
        let mut retry = false;
        let mut open = None;
        let title = format!("{} NEWS", self.config.runtime.name().to_uppercase());
        boxed(ui, &title, |ui| {
            if self.config.runtime == Runtime::Vodka {
                use launcher::runtime::vodka;
                ui.add(
                    egui::Label::new(
                        RichText::new(vodka::DISCONTINUED)
                            .font(style::head(22.0))
                            .color(style::WARN),
                    )
                    .wrap(),
                );
                for text in [vodka::DISCONTINUED_WHY, vodka::DISCONTINUED_HERE] {
                    ui.add_space(4.0);
                    ui.add(egui::Label::new(RichText::new(text).size(14.0)).wrap());
                }
                if self.install.blocked() {
                    return;
                }
                ui.add_space(10.0);
            }
            match self.install.newest() {
                Err(_) if self.install.blocked() => {
                    let why = blocked_on_github(self.config.runtime.name());
                    ui.add(egui::Label::new(RichText::new(why).size(14.0)).wrap());
                }
                Err(why) => {
                    let name = self.config.runtime.name();
                    ui.label(RichText::new(format!("{name} releases: {why}")).color(style::DIM));
                    retry = self.install.failed() && ui.button("Try Again").clicked();
                }
                Ok(release) => {
                    let kind = if release.prerelease {
                        "Pre-Release"
                    } else {
                        "Release"
                    };
                    let date = release.published.get(..10).unwrap_or_default();
                    ui.label(
                        RichText::new(format!("{} {}", self.config.runtime.name(), release.tag))
                            .font(style::head(22.0)),
                    );
                    ui.label(
                        RichText::new(format!("{kind}, {date}"))
                            .size(13.0)
                            .color(style::DIM),
                    );
                    ui.add_space(4.0);
                    if !release.page.is_empty()
                        && ui
                            .button(RichText::new("OPEN ON GITHUB").font(style::head(20.0)))
                            .clicked()
                    {
                        open = Some(release.page.clone());
                    }
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt("news")
                        .max_height(240.0)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            notes::show(ui, &release.notes, &release.page);
                        });
                }
            }
        });
        if retry {
            self.fetch_releases(true);
        }
        if let Some(page) = open
            && let Err(error) = launcher::host::open(page)
        {
            self.message = format!("Could not open the page: {error}");
        }
    }
}

/// Why a runtime cannot be downloaded, when GitHub refuses its repository.
pub(super) fn blocked_on_github(name: &str) -> String {
    format!(
        "GitHub has blocked the {name} repository after a copyright (DMCA) notice, so the launcher cannot download {name} or show its release notes. If you already have {name}, choose its folder on the Install page and play as before."
    )
}

/// The dark box of the Play page, with its title and pink rule.
fn boxed(ui: &mut egui::Ui, title: &str, contents: impl FnOnce(&mut egui::Ui)) {
    Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 215))
        .corner_radius(4)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(style::head(28.0)));
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, style::PINK);
            ui.add_space(8.0);
            contents(ui);
        });
}
