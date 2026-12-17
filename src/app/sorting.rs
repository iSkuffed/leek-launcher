//! Sorting and filtering for the lists that have numbers to compare: Run
//! History and the Scoreboard's tabs. Each list's builder hands over its rows
//! with the figures behind them (`Sortable`), and `View::arrange` orders them.

use super::{App, MenuRow, Page};
use crate::style::{self, Icon};
use eframe::egui::{self, Frame, Margin, RichText, Sense, vec2};

/// Which list is on show; what it can be sorted by depends on it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    Runs,
    Combined,
    Players,
    PortBuilds,
    PortNews,
    BuildWatch,
}

/// One way to order a list.
struct By {
    label: &'static str,
    /// An index into `Sortable::nums`; `None`: by name.
    num: Option<usize>,
    /// Whether a first press puts the biggest first.
    biggest_first: bool,
}

const fn by(label: &'static str, num: usize, biggest_first: bool) -> By {
    By { label, num: Some(num), biggest_first }
}

const NAME: By = By { label: "Name", num: None, biggest_first: false };

impl Context {
    fn options(self) -> &'static [By] {
        const RUNS: &[By] = &[
            by("Date", 0, true),
            by("Average FPS", 1, true),
            by("Slowest 1% FPS", 2, true),
            by("Length", 3, true),
        ];
        const COMBINED: &[By] = &[by("Score", 0, true), by("FPS", 1, true), by("Rating", 2, true), NAME];
        const PLAYERS: &[By] = &[by("FPS", 0, true), by("Runs", 1, true), by("Crashes", 2, false), NAME];
        const PORT: &[By] = &[by("Progress", 0, true), by("FPS", 1, true), by("Testers", 2, true), NAME];
        const NEWS: &[By] = &[by("Date", 0, true)];
        const BUILDWATCH: &[By] = &[by("Score", 0, true), by("FPS", 1, true), by("Stability", 2, true), NAME];
        match self {
            Self::Runs => RUNS,
            Self::Combined => COMBINED,
            Self::Players => PLAYERS,
            Self::PortBuilds => PORT,
            Self::PortNews => NEWS,
            Self::BuildWatch => BUILDWATCH,
        }
    }

    /// Whether the list has builds the launcher can run.
    fn has_support(self) -> bool {
        matches!(self, Self::PortBuilds | Self::BuildWatch)
    }

    /// What the list already is ordered by, before anything is chosen.
    fn first_sort(self) -> Option<(usize, bool)> {
        (self == Self::Runs).then_some((0, true))
    }
}

/// A row and the figures it can be ordered and filtered by.
pub(super) struct Sortable {
    pub name: String,
    /// Words the text filter also looks in.
    pub tags: String,
    /// In the order of the list's `options`; `None`: not reported.
    pub nums: Vec<Option<f64>>,
    pub supported: bool,
}

pub(super) const RESULTS: [&str; 5] = ["All Results", "Clean Exit", "Crashed", "Did Not Start", "Stopped"];
pub(super) const RUNTIMES: [&str; 3] = ["All Runtimes", "LARP", "Vodka"];

/// What the player chose to see: reset whenever the list changes.
#[derive(Default)]
pub(super) struct View {
    at: Option<(u8, usize)>,
    /// An index into the list's `options`, and whether the biggest is first.
    pub sort: Option<(usize, bool)>,
    pub text: String,
    pub supported_only: bool,
    /// Indices into `RESULTS` and `RUNTIMES`.
    pub result: usize,
    pub runtime: usize,
}

impl View {
    /// Anything that hides rows.
    pub fn filtering(&self) -> bool {
        !self.text.trim().is_empty() || self.supported_only || self.result > 0 || self.runtime > 0
    }

    fn enter(&mut self, page: u8, tab: usize, context: Context) {
        if self.at != Some((page, tab)) {
            *self = View { at: Some((page, tab)), sort: context.first_sort(), ..View::default() };
        }
    }

    /// The rows that pass the filter, in the order chosen. Sections keep
    /// their places; the order applies inside each one.
    pub fn arrange(&self, context: Context, items: Vec<(Sortable, MenuRow)>) -> Vec<MenuRow> {
        let query = self.text.trim().to_lowercase();
        let mut items: Vec<_> = items
            .into_iter()
            .filter(|(sortable, _)| {
                (query.is_empty()
                    || sortable.name.to_lowercase().contains(&query)
                    || sortable.tags.to_lowercase().contains(&query))
                    && (!self.supported_only || sortable.supported)
            })
            .collect();
        let Some((chosen, biggest_first)) = self.sort else {
            return items.into_iter().map(|(_, row)| row).collect();
        };
        let Some(by) = context.options().get(chosen) else {
            return items.into_iter().map(|(_, row)| row).collect();
        };
        let mut sections: Vec<Option<String>> = Vec::new();
        for (_, row) in &items {
            if !sections.contains(&row.group) {
                sections.push(row.group.clone());
            }
        }
        let place = |row: &MenuRow| sections.iter().position(|s| *s == row.group);
        items.sort_by(|(a, a_row), (b, b_row)| {
            let by_name = || a.name.to_lowercase().cmp(&b.name.to_lowercase());
            place(a_row).cmp(&place(b_row)).then_with(|| match by.num {
                None if biggest_first => by_name().reverse(),
                None => by_name(),
                Some(n) => {
                    let (x, y) = (a.nums.get(n).copied().flatten(), b.nums.get(n).copied().flatten());
                    match (x, y) {
                        // a figure that is not there goes last either way
                        (None, None) => by_name(),
                        (None, _) => std::cmp::Ordering::Greater,
                        (_, None) => std::cmp::Ordering::Less,
                        (Some(x), Some(y)) if biggest_first => y.total_cmp(&x).then_with(by_name),
                        (Some(x), Some(y)) => x.total_cmp(&y).then_with(by_name),
                    }
                }
            })
        });
        items.into_iter().map(|(_, row)| row).collect()
    }
}

impl App {
    /// The list on show, when it is one that can be sorted.
    pub(super) fn sort_context(&self) -> Option<Context> {
        match self.page {
            Page::History if self.tab == 0 => Some(Context::Runs),
            Page::PortWatch => Some(self.watch_context()),
            _ => None,
        }
    }

    /// The sort and filter bar under the page's tabs.
    pub(super) fn sort_bar(&mut self, ui: &mut egui::Ui) {
        let Some(context) = self.sort_context() else {
            return;
        };
        self.view.enter(self.page as u8, self.tab, context);
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let options = context.options();
            ui.label(RichText::new("SORT BY").font(style::head(18.0)).color(style::DIM));
            for (n, option) in options.iter().enumerate() {
                let current = self.view.sort.filter(|(chosen, _)| *chosen == n);
                let color = if current.is_some() { style::TEXT } else { style::DIM };
                let response = ui
                    .add(egui::Label::new(RichText::new(option.label.to_uppercase()).font(style::head(18.0)).color(color)).sense(Sense::click()))
                    .on_hover_text(match (current, option.num.is_none()) {
                        (Some((_, true)), false) => format!("Sorted by {}, biggest first. Press to put the smallest first.", option.label),
                        (Some((_, false)), false) => format!("Sorted by {}, smallest first. Press to put the biggest first.", option.label),
                        (Some((_, true)), true) => "Sorted by Name, Z to A. Press for A to Z.".to_owned(),
                        (Some((_, false)), true) => "Sorted by Name, A to Z. Press for Z to A.".to_owned(),
                        (None, true) => "Sort by Name, A to Z".to_owned(),
                        (None, false) => format!("Sort by {}", option.label),
                    })
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if let Some((_, biggest_first)) = current {
                    // pointing down: the biggest, or Z, comes first
                    let c = response.rect.right_center() + vec2(9.0, 0.0);
                    let points = if biggest_first {
                        [(-5.0_f32, -3.0_f32), (5.0, -3.0), (0.0, 4.0)]
                    } else {
                        [(-5.0, 3.0), (5.0, 3.0), (0.0, -4.0)]
                    }
                    .map(|(x, y)| c + vec2(x, y))
                    .to_vec();
                    ui.painter().add(egui::Shape::convex_polygon(points, style::TEXT, egui::Stroke::NONE));
                    ui.add_space(10.0);
                }
                if response.clicked() {
                    self.view.sort = Some(match current {
                        Some((_, biggest_first)) => (n, !biggest_first),
                        None => (n, option.biggest_first),
                    });
                    self.selected = 0;
                    self.scroll_to_selected = true;
                }
            }
            ui.add_space(10.0);
            let before = (self.view.text.clone(), self.view.supported_only, self.view.result, self.view.runtime);
            Frame::new()
                .fill(egui::Color32::from_black_alpha(20))
                .stroke(egui::Stroke::new(1.0_f32, style::DIM.gamma_multiply(0.65)))
                .corner_radius(6.0)
                .inner_margin(Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
                        style::icon(ui.painter(), Icon::Search, rect.center(), 16.0, style::TEXT);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.view.text)
                                .id(egui::Id::new("list-filter"))
                                .font(style::body(15.0))
                                .hint_text("Filter By Name")
                                .desired_width(130.0)
                                .return_key(None)
                                .frame(false),
                        )
                        .on_hover_text("Only rows with these words in their name or details are listed");
                    });
                });
            let chip = |ui: &mut egui::Ui, label: &str, on: bool, tip: &str| {
                let color = if on { style::PINK } else { style::DIM };
                ui.add(egui::Label::new(RichText::new(label.to_uppercase()).font(style::head(18.0)).color(color)).sense(Sense::click()))
                    .on_hover_text(tip)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
            };
            if context.has_support()
                && chip(
                    ui,
                    if self.view.supported_only { "Supported Only: On" } else { "Supported Only: Off" },
                    self.view.supported_only,
                    "On: list only builds Leek Launcher can run (LARP and Vodka).",
                )
            {
                self.view.supported_only = !self.view.supported_only;
            }
            if context == Context::Runs {
                let tip = "Press to show only runs that ended this way.";
                if chip(ui, RESULTS[self.view.result], self.view.result > 0, tip) {
                    self.view.result = (self.view.result + 1) % RESULTS.len();
                }
                let tip = "Press to show only runs of one runtime.";
                if chip(ui, RUNTIMES[self.view.runtime], self.view.runtime > 0, tip) {
                    self.view.runtime = (self.view.runtime + 1) % RUNTIMES.len();
                }
            }
            if self.view.filtering()
                && chip(ui, "Clear Filters", false, "Show every row again")
            {
                self.view.text.clear();
                self.view.supported_only = false;
                self.view.result = 0;
                self.view.runtime = 0;
            }
            if before != (self.view.text.clone(), self.view.supported_only, self.view.result, self.view.runtime) {
                self.selected = 0;
                self.scroll_to_selected = true;
            }
        });
    }
}
