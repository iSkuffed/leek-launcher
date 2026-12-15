//! Anonymous run reports: the setting, the one-time question, the page that
//! shows exactly what would be sent, and sending once the player said Yes.
//! What a report holds and how it is built is in `launcher::report`.

use super::{
    App, Done, MenuRow, chrome,
    install::Row,
    pad::Nav,
};
use crate::style::{self, Control, Event};
use eframe::egui::{self, Color32, Frame, Margin, RichText, vec2};
use launcher::{
    history::Run,
    report::{self, Hardware},
};

/// The question, or the report shown for reading. Yes and No are the only
/// ways out of the question.
pub(super) struct Disclosure {
    ask: bool,
    /// The run the report is of, which Yes sends too; `None` shows a sample.
    run: Option<Run>,
    /// The report as it reads, or why there is none; `None` while reading this PC.
    shown: Option<Result<String, String>>,
    /// The button the keyboard or pad is on: 0 is Yes, 1 is No.
    choice: usize,
}

/// What the setting says, and how it reads when it is Yes.
const SAYS: &str = "Sent: which runtime played (LARP or Vodka) and its version, your operating system, graphics card and driver, processor model, memory in GB, the Proton version (Linux), the upscaler and frame generator the run used, average and slowest 1% FPS, how many minutes it lasted, and how it ended (clean, crashed, did not start or stopped).\n\nNot sent: your name, your IP address (the collector does not read or store it), game or folder paths, any account, or any ID that could tell your reports apart from anyone else's. The collector adds only the date.";

impl App {
    /// The two rows: the setting, and the page that shows what it sends.
    pub(super) fn sharing_rows(
        &self,
        row: &impl Fn(Row, &str, Control, &str) -> MenuRow,
    ) -> Vec<MenuRow> {
        let share = self.config.share_reports;
        let mut setting = row(
            Row::ShareReports,
            "Share Anonymous Run Reports",
            Control::Pick(
                match share {
                    None => "Not Asked Yet (Default No)",
                    Some(true) => "Yes (Default No)",
                    Some(false) => "No (Default No)",
                }
                .to_owned(),
            ),
            &format!(
                "When a run of the game ends, Leek Launcher can send one small anonymous report to a public collector, so players can see which runtime works best on which graphics cards. Nothing is sent unless this is Yes.\n\n{SAYS}\n\nA report is sent once, from this PC. If it does not arrive it is dropped, not kept for later. Runs shorter than a minute send nothing. The results are public only when at least 5 runs agree for the same runtime and graphics card family; see Community Results in Port Watch.\n\nYes sends reports. No sends nothing. Reset sets it back to No."
            ),
        );
        setting.can_reset = share == Some(true);
        setting.footnote = match share {
            None => "You have not been asked yet. You are asked once, after your first run of a minute or more, and No is final. Choosing this row asks now.",
            Some(_) => "Collector: leek-reports.leeklauncher.workers.dev. Press the row below to read the exact report.",
        }
        .to_owned();
        let latest = self.runs.iter().any(report::worth_reporting);
        let mut show = row(
            Row::ShowReport,
            "Show Exactly What Would Be Sent",
            Control::Button {
                value: if latest {
                    "Your Latest Run".to_owned()
                } else {
                    "Sample From This PC".to_owned()
                },
                action: "SHOW".to_owned(),
            },
            "Shows the real report, written by the same code that sends it: for your latest run of a minute or more, or, while there is none, a sample whose graphics card, processor and system are read from this PC and whose frame rates are made-up examples. Looking sends nothing.",
        );
        show.footnote = "Works whether sharing is Yes or No.".to_owned();
        vec![setting, show]
    }

    /// The setting's row: asks the first time, and then switches Yes and No.
    pub(super) fn change_sharing(&mut self, event: Event) {
        match (self.config.share_reports, event) {
            (Some(true), Event::Reset) => self.answer_sharing(false, None),
            (_, Event::Reset) => {}
            (None, _) => self.show_report(true, None),
            (Some(now), _) => self.answer_sharing(!now, None),
        }
    }

    fn answer_sharing(&mut self, share: bool, run: Option<Run>) {
        self.config.share_reports = Some(share);
        self.save_config();
        if share && let Some(run) = run {
            self.send_report(run);
        }
    }

    /// Opens the report for reading, or as the question. `run` is the run a
    /// question is about; with none, the newest run worth a report, or a sample.
    pub(super) fn show_report(&mut self, ask: bool, run: Option<Run>) {
        if self.disclosure.is_some() {
            return;
        }
        let run = run.or_else(|| self.runs.iter().find(|r| report::worth_reporting(r)).cloned());
        let (of, runtime) = (run.clone(), self.config.runtime);
        self.disclosure = Some(Disclosure {
            ask,
            run,
            shown: None,
            choice: 1,
        });
        self.background(move || {
            let run = of.unwrap_or_else(|| report::sample(runtime));
            Done::Disclosure(report::build(&run, &Hardware::detect()).map(|r| r.pretty()))
        });
    }

    pub(super) fn disclosed(&mut self, result: Result<String, String>) {
        if let Some(disclosure) = &mut self.disclosure {
            disclosure.shown = Some(result);
        }
    }

    /// A run was just filed: send its report when the player said Yes, or ask
    /// the one time when they have not said anything.
    pub(super) fn run_filed(&mut self, run: Run) {
        match self.config.share_reports {
            Some(true) => self.send_report(run),
            None if report::worth_reporting(&run) => self.show_report(true, Some(run)),
            _ => {}
        }
    }

    /// One try on its own thread; nothing waits for it and nothing keeps it.
    pub(super) fn send_report(&self, run: Run) {
        let share = self.config.share_reports;
        std::thread::spawn(move || {
            if share == Some(true) {
                report::submit(share, &run, &Hardware::detect(), report::post);
            }
        });
    }

    /// What the shared results say to run on this PC, when they say anything.
    pub(super) fn advice(&mut self) -> Option<report::Advice> {
        if !self.community.as_ref().is_some_and(|c| !c.results.is_empty()) {
            return None;
        }
        let Some(pc) = &self.pc else {
            // this PC is read once, off the drawing thread
            if !std::mem::replace(&mut self.pc_reading, true) {
                self.background(|| Done::Hardware(Hardware::detect()));
            }
            return None;
        };
        report::recommend(self.community.as_ref()?, &pc.gpu)
    }

    /// The keyboard and pad while the question or the report is open.
    pub(super) fn disclosure_input(&mut self, ctx: &egui::Context) {
        let (navs, used_keyboard) = Self::keys(ctx, false);
        if used_keyboard {
            self.pad.used_keyboard();
        }
        let (focused, now) = ctx.input(|i| (i.focused, i.time));
        let mut navs = navs;
        navs.extend(self.pad.poll(focused, self.game_running(), now));
        for nav in navs {
            let Some(disclosure) = &mut self.disclosure else {
                return;
            };
            match nav {
                Nav::Left | Nav::Right | Nav::Up | Nav::Down if disclosure.ask => {
                    disclosure.choice = 1 - disclosure.choice;
                }
                Nav::Select if disclosure.ask => {
                    let (share, run) = (disclosure.choice == 0, disclosure.run.take());
                    self.disclosure = None;
                    self.answer_sharing(share, run);
                }
                // the question is answered, not escaped
                Nav::Select | Nav::Back if !disclosure.ask => self.disclosure = None,
                _ => {}
            }
        }
    }

    pub(super) fn disclosure_dialog(&mut self, ctx: &egui::Context) {
        let Some(disclosure) = &self.disclosure else {
            return;
        };
        let (ask, choice) = (disclosure.ask, disclosure.choice);
        let sample = disclosure.run.is_none();
        let text = disclosure.shown.clone();
        let mut answer = None;
        let mut close = false;
        let mut frame_area = ctx.content_rect();
        frame_area.min.y += chrome::HEADROOM;
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, "share-dim".into()))
            .rect_filled(frame_area, 0.0, Color32::from_black_alpha(130));
        let frame = Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 250))
            .corner_radius(4)
            .inner_margin(Margin::same(20));
        let high = (frame_area.height() - 150.0).max(240.0);
        let modal = egui::Modal::new("share-reports".into())
            .frame(frame)
            .backdrop_color(Color32::TRANSPARENT)
            .show(ctx, |ui| {
                ui.set_width(700.0_f32.min(frame_area.width() - 80.0));
                let title = if ask {
                    "SHARE ANONYMOUS RUN REPORTS?"
                } else {
                    "WHAT WOULD BE SENT"
                };
                ui.label(RichText::new(title).font(style::head(30.0)));
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::PINK);
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(high - 130.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let say = |ui: &mut egui::Ui, text: &str| {
                            ui.add(egui::Label::new(RichText::new(text).size(14.5)).wrap());
                            ui.add_space(8.0);
                        };
                        if ask {
                            say(ui, "When a run of the game ends, Leek Launcher can send one small report about it, so players can see which runtime works best on which graphics cards. It is your choice, and nothing is sent unless you answer Yes.");
                        }
                        say(ui, SAYS);
                        if ask {
                            say(ui, "A report is sent once. If it does not arrive it is dropped, not kept for later. Runs shorter than a minute send nothing. Results are shown publicly only when at least 5 runs agree for the same runtime and graphics card family.\n\nYou are asked this once. If you answer No you will not be asked again. You can change your answer later in Install, under Launcher Settings, Share Anonymous Run Reports.");
                        }
                        let lead = if sample {
                            "No run of a minute or more is recorded yet, so this is a sample. The system, graphics card and processor are read from this PC; the frame rates and minutes are made-up examples. Line breaks are added for reading."
                        } else {
                            "This is the report of your latest run of a minute or more, exactly as it would be sent. Line breaks are added for reading."
                        };
                        say(ui, lead);
                        match &text {
                            None => {
                                ui.label(RichText::new("Reading this PC…").color(style::DIM));
                            }
                            Some(Err(why)) => {
                                ui.label(RichText::new(why).color(style::WARN));
                            }
                            Some(Ok(json)) => {
                                Frame::NONE
                                    .fill(Color32::from_black_alpha(110))
                                    .corner_radius(3)
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(json).monospace().size(12.5),
                                            )
                                            .selectable(true),
                                        );
                                    });
                            }
                        }
                    });
                ui.add_space(12.0);
                let button = |ui: &mut egui::Ui, text: &str, on: bool| {
                    ui.add(
                        egui::Button::new(RichText::new(text).font(style::head(22.0)))
                            .selected(on)
                            .min_size(vec2(250.0, 36.0)),
                    )
                    .clicked()
                };
                ui.horizontal(|ui| {
                    if ask {
                        if button(ui, "YES, SHARE REPORTS", choice == 0) {
                            answer = Some(true);
                        }
                        if button(ui, "NO, DO NOT SHARE", choice == 1) {
                            answer = Some(false);
                        }
                    } else {
                        close = button(ui, "CLOSE", true);
                    }
                });
            });
        // Esc and a click outside close the report, never the question
        close |= !ask && modal.should_close();
        if let Some(share) = answer {
            let run = self.disclosure.take().and_then(|d| d.run);
            self.answer_sharing(share, run);
        } else if close {
            self.disclosure = None;
        }
    }
}
