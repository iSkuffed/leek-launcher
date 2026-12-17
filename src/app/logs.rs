//! Logs: what the game and the launcher's scripts wrote, in full.

use super::{App, style};
use eframe::egui::{self, Align, Color32, Frame, Margin, RichText, Sense};
use std::{
    io::{Read as _, Seek as _, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// A log longer than this shows its last part; the file has the rest.
const MOST: u64 = 2 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Logs {
    /// The file the lines were read from, and when it was last read.
    shown: Option<PathBuf>,
    looked: Option<Instant>,
    lines: Vec<String>,
    /// Only the end of a long file is shown.
    cut: bool,
    /// Whether the file is there at all.
    found: bool,
    /// Stay at the newest line.
    follow: bool,
    filter: String,
}

/// The last part of a file as lines, and whether the beginning was left out.
fn read(path: &Path) -> Option<(Vec<String>, bool)> {
    let mut file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let cut = length > MOST;
    file.seek(SeekFrom::Start(length.saturating_sub(MOST))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let text = launcher::game::without_colors(&String::from_utf8_lossy(&bytes));
    let mut lines = text.lines().map(str::to_owned);
    if cut {
        // the first line is most likely half
        lines.next();
    }
    Some((lines.collect(), cut))
}

impl App {
    /// The logs there can be, each with its tab's name: the game's own, the
    /// launch script's, and first-time setup's.
    pub(super) fn log_files(&self) -> Vec<(&'static str, PathBuf)> {
        let script = self.paths.state.join("play.log");
        let own = self
            .config
            .entry()
            .dir
            .as_deref()
            .and_then(|dir| self.config.runtime.game_log(dir));
        let mut files = Vec::new();
        match own {
            Some(own) => files.extend([("Game", own), ("Launch Script", script)]),
            None => files.push(("Game", script)),
        }
        files.push(("Setup", self.paths.state.join("setup.log")));
        files
    }

    pub(super) fn logs(&mut self, ui: &mut egui::Ui) {
        let files = self.log_files();
        let Some((name, path)) = files.get(self.tab).or(files.first()).cloned() else {
            return;
        };
        let logs = &mut self.logs;
        // once a second, or at once for another file
        if logs.shown.as_deref() != Some(&path)
            || logs.looked.is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            let again = logs.shown.as_deref() == Some(&path);
            let read = read(&path);
            logs.found = read.is_some();
            let (lines, cut) = read.unwrap_or_default();
            logs.lines = lines;
            logs.cut = cut;
            logs.looked = Some(Instant::now());
            if !again {
                logs.shown = Some(path.clone());
                logs.follow = true;
            }
        }
        let query = logs.filter.trim().to_lowercase();
        let shown: Vec<usize> = (0..logs.lines.len())
            .filter(|&n| query.is_empty() || logs.lines[n].to_lowercase().contains(&query))
            .collect();

        let mut open = false;
        let mut copy = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.add(
                egui::Label::new(
                    RichText::new(super::short(&path)).size(13.0).color(style::DIM),
                )
                .truncate(),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                let chip = |ui: &mut egui::Ui, label: &str, tip: &str| {
                    ui.add(
                        egui::Label::new(RichText::new(label).font(style::head(18.0)).color(style::TEXT))
                            .sense(Sense::click()),
                    )
                    .on_hover_text(tip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                };
                open = chip(ui, "OPEN FILE", "Open the log file in your default program");
                copy = chip(ui, "COPY ALL", "Copy every line shown here to the clipboard");
                let on = self.logs.follow;
                if chip(
                    ui,
                    if on { "FOLLOW LATEST: ON" } else { "FOLLOW LATEST: OFF" },
                    "On: the view stays at the newest line as the log grows. Scrolling up turns it off.",
                ) {
                    self.logs.follow = !on;
                }
                Frame::new()
                    .fill(Color32::from_black_alpha(20))
                    .stroke(egui::Stroke::new(1.0_f32, style::DIM.gamma_multiply(0.65)))
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(9, 3))
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.logs.filter)
                                .id(egui::Id::new("list-filter"))
                                .font(style::body(15.0))
                                .hint_text("Filter Lines")
                                .desired_width(130.0)
                                .return_key(None)
                                .frame(false),
                        )
                        .on_hover_text("Only lines with these words are shown");
                    });
            });
        });
        ui.add_space(8.0);

        let logs = &mut self.logs;
        Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 215))
            .corner_radius(4)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                let height = (ui.available_height() - 4.0).max(120.0);
                ui.set_height(height);
                ui.set_width(ui.available_width());
                if !logs.found {
                    ui.label(
                        RichText::new(match name {
                            "Setup" => "No setup has run yet. Run First-Time Setup on the Install page and its output is listed here.",
                            _ => "No log yet. Press Play, and what the game writes is listed here.",
                        })
                        .color(style::DIM),
                    );
                    return;
                }
                if logs.lines.is_empty() {
                    ui.label(RichText::new("The log is empty so far.").color(style::DIM));
                    return;
                }
                if shown.is_empty() {
                    ui.label(RichText::new("No line has those words.").color(style::DIM));
                    return;
                }
                if logs.cut {
                    ui.label(
                        RichText::new("The log is long, so the last 2 MB are shown. Open File has all of it.")
                            .size(12.5)
                            .color(style::WARN),
                    );
                }
                let font = egui::FontId::monospace(12.5);
                let row = ui.fonts_mut(|fonts| fonts.row_height(&font));
                ui.spacing_mut().item_spacing.y = 0.0;
                let before = logs.follow;
                let area = egui::ScrollArea::both()
                    .id_salt("log")
                    .auto_shrink(false)
                    .stick_to_bottom(logs.follow)
                    .show_rows(ui, row, shown.len(), |ui, range| {
                        for &n in &shown[range] {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&logs.lines[n]).font(font.clone()).color(style::TEXT),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend),
                            );
                        }
                    });
                // scrolling away from the end ends following; reaching it again resumes it
                let at_end = area.state.offset.y + area.inner_rect.height() >= area.content_size.y - 2.0;
                let moved = ui.input(|i| i.raw_scroll_delta.y != 0.0 || i.pointer.any_down());
                if before && !at_end && moved {
                    logs.follow = false;
                } else if !before && at_end && moved {
                    logs.follow = true;
                }
            });
        if open
            && let Err(error) = launcher::host::open(&path)
        {
            self.message = format!("Could not open the log: {error}");
        }
        if copy {
            let text: Vec<&str> = shown.iter().map(|&n| self.logs.lines[n].as_str()).collect();
            ui.ctx().copy_text(text.join("\n"));
            self.message = format!("Copied {} lines.", text.len());
        }
    }
}
