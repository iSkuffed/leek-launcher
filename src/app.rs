//! The window: the sidebar, the page frame, keyboard moves and background
//! work. The pages themselves are in `app/`.

pub mod chrome;
mod haze;
mod install;
mod options;
mod play;
mod settings;
mod updates;

use crate::style::{self, Control, Event};
use eframe::egui::{
    self, Align, Align2, Frame, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, pos2, vec2,
};
use launcher::{
    ABOUT, SUBTITLE,
    config::{self, Config},
    net::Asset,
    runtime::{Runtime, Vars, larp::env},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

#[derive(Default)]
pub struct Options {
    pub config_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub page: String,
}

pub struct Paths {
    pub config: PathBuf,
    pub state: PathBuf,
    pub share: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Play,
    Settings,
    Options,
    Install,
}

const PAGES: [(Page, &str, &str); 4] = [
    (Page::Play, "▶", "Play"),
    (Page::Settings, "⚙", "Game Settings"),
    (Page::Options, "⚡", "Launch Options"),
    (Page::Install, "⬇", "Install"),
];

/// What a row changes.
enum Action {
    Setting(String),
    Launch(usize),
    Install(install::Row),
}

struct MenuRow {
    action: Action,
    label: String,
    control: Control,
    /// Right-hand panel.
    about: String,
    /// What the user should know about this row, shown highlighted.
    warning: Option<String>,
    /// Marks the row in the list: what it shows is not what counts.
    flag: bool,
    /// A quiet line under the text.
    footnote: String,
}

enum PickFor {
    RuntimeDir,
    GameExe,
    InstallDir,
    Setting(String),
}

/// What background threads send back.
enum Done {
    Releases(Result<(Vec<Asset>, Vec<Asset>), String>),
    Installed(Result<PathBuf, String>),
    Vise(Result<String, String>),
    Picked(PickFor, Option<PathBuf>),
}

/// The download in progress.
struct Job {
    what: &'static str,
    total: u64,
    done: Arc<AtomicU64>,
}

impl Job {
    fn percent(&self) -> String {
        let done = self.done.load(Ordering::Relaxed);
        match self.total {
            0 => String::new(),
            total if done >= total => "unpacking…".to_owned(),
            total => format!("{}%", done * 100 / total),
        }
    }
}

pub struct App {
    ctx: egui::Context,
    paths: Paths,
    data_override: Option<PathBuf>,
    config: Config,
    linux_env: Vars,
    data_home: PathBuf,
    page: Page,
    tab: usize,
    selected: usize,
    scroll_to_selected: bool,
    settings: settings::Settings,
    play: play::Play,
    install: install::Install,
    updates: updates::Updates,
    backdrop: egui::TextureHandle,
    haze: haze::Haze,
    logo: egui::TextureHandle,
    game_logo: egui::TextureHandle,
    chrome: chrome::Chrome,
    job: Option<Job>,
    dialog_open: bool,
    sender: mpsc::Sender<Done>,
    receiver: mpsc::Receiver<Done>,
    /// The footer's line: the last result or error.
    message: String,
}

/// A path with the home folder written `~`.
fn short(path: &Path) -> String {
    match path.strip_prefix(config::home()) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Paths, options: Options) -> Self {
        style::install(&cc.egui_ctx);
        let (mut config, problem) = config::load(&paths.config);
        let linux_env = env::linux_env();
        let data_home = options
            .data_dir
            .clone()
            .unwrap_or_else(|| env::data_home(&linux_env));
        // someone who already runs LARP has the game's path written down there
        if config.game_exe.is_none() {
            config.game_exe = linux_env
                .get("LARP_GAME_EXE")
                .map(PathBuf::from)
                .filter(|p| p.is_file());
        }
        let page = match options.page.as_str() {
            "settings" => Page::Settings,
            "options" => Page::Options,
            "install" => Page::Install,
            _ if config.entry().dir.is_none() && options.page.is_empty() => Page::Install,
            _ => Page::Play,
        };
        let (sender, receiver) = mpsc::channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            paths,
            data_override: options.data_dir,
            config,
            linux_env,
            data_home,
            page: Page::Play,
            tab: 0,
            selected: 0,
            scroll_to_selected: false,
            settings: settings::Settings::default(),
            play: play::Play::default(),
            install: install::Install::default(),
            updates: updates::Updates::default(),
            backdrop: style::backdrop(&cc.egui_ctx),
            haze: haze::Haze::new(cc),
            logo: style::logo(&cc.egui_ctx),
            game_logo: style::game_logo(&cc.egui_ctx),
            chrome: chrome::Chrome::default(),
            job: None,
            dialog_open: false,
            sender,
            receiver,
            message: problem.unwrap_or_default(),
        };
        app.go(page);
        if !app.config.update_check_off {
            app.check_for_updates();
        }
        app
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        self.tab = 0;
        self.selected = 0;
        self.scroll_to_selected = true;
        if page == Page::Install {
            self.fetch_releases(false);
        }
    }

    fn save_config(&mut self) {
        if let Err(error) = config::save(&self.paths.config, &self.config) {
            self.message = format!("Not saved: {error:#}");
        }
    }

    /// Runs `work` off the drawing thread and hands its result to `update`.
    fn background(&self, work: impl FnOnce() -> Done + Send + 'static) {
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            // the window may have closed meanwhile
            let _ = sender.send(work());
            ctx.request_repaint();
        });
    }

    /// A folder or file chooser, without blocking the window.
    fn pick(&mut self, what: PickFor) {
        if std::mem::replace(&mut self.dialog_open, true) {
            return;
        }
        self.background(move || {
            let dialog = rfd::FileDialog::new();
            let path = match what {
                PickFor::GameExe => dialog
                    .set_title("Choose game_scarlett_master.exe")
                    .add_filter("Game executable", &["exe"])
                    .pick_file(),
                PickFor::RuntimeDir => dialog.set_title("Choose the runtime folder").pick_folder(),
                PickFor::InstallDir => dialog.set_title("Choose where to install").pick_folder(),
                PickFor::Setting(_) => dialog.set_title("Choose a folder").pick_folder(),
            };
            Done::Picked(what, path)
        });
    }

    fn receive(&mut self) {
        while let Ok(done) = self.receiver.try_recv() {
            match done {
                Done::Releases(result) => self.install.fetched(result),
                Done::Installed(result) => {
                    self.job = None;
                    match result {
                        Ok(dir) => {
                            self.message = format!("Installed in {}", short(&dir));
                            self.config.entry_mut().dir = Some(dir);
                            self.save_config();
                        }
                        Err(error) => self.message = error,
                    }
                }
                Done::Vise(result) => {
                    self.job = None;
                    self.message = result.unwrap_or_else(|error| error);
                }
                Done::Picked(what, path) => {
                    self.dialog_open = false;
                    if let Some(path) = path {
                        self.picked(what, path);
                    }
                }
            }
        }
    }

    fn rows(&self) -> Vec<MenuRow> {
        match self.page {
            Page::Play => Vec::new(),
            Page::Settings => self.setting_rows(),
            Page::Options => self.option_rows(),
            Page::Install => self.install_rows(),
        }
    }

    fn apply(&mut self, action: &Action, event: Event) {
        match action {
            Action::Setting(key) => self.change_setting(key, event),
            Action::Launch(option) => self.change_option(*option, event),
            Action::Install(row) => self.change_install(*row, event),
        }
    }

    fn tab_names(&self) -> Vec<String> {
        match self.page {
            Page::Settings => self.settings.tabs(),
            _ => Vec::new(),
        }
    }

    fn turn_tab(&mut self, by: i32) {
        let tabs = self.tab_names().len() as i32;
        if tabs > 0 {
            self.tab = (self.tab as i32 + by).rem_euclid(tabs) as usize;
            self.selected = 0;
            self.scroll_to_selected = true;
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        for (n, key) in [Key::Num1, Key::Num2, Key::Num3, Key::Num4]
            .into_iter()
            .enumerate()
        {
            if pressed(key) {
                self.go(PAGES[n].0);
            }
        }
        if self.page == Page::Play {
            if pressed(Key::Enter) {
                self.play_or_set_up();
            }
            return;
        }
        if pressed(Key::Q) || pressed(Key::PageUp) {
            self.turn_tab(-1);
        }
        if pressed(Key::E) || pressed(Key::PageDown) {
            self.turn_tab(1);
        }
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        self.selected = self.selected.min(last);
        if pressed(Key::ArrowUp) {
            self.selected = self.selected.checked_sub(1).unwrap_or(last);
            self.scroll_to_selected = true;
        }
        if pressed(Key::ArrowDown) {
            self.selected = if self.selected == last {
                0
            } else {
                self.selected + 1
            };
            self.scroll_to_selected = true;
        }
        let event = if pressed(Key::ArrowLeft) {
            Event::Step(-1)
        } else if pressed(Key::ArrowRight) {
            Event::Step(1)
        } else if pressed(Key::Enter) {
            Event::Activate
        } else {
            return;
        };
        self.apply(&rows[self.selected].action, event);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter();
        let area = ui.max_rect();
        painter.rect_filled(area, 0.0, style::PLUM);
        let left = area.left() + 20.0;
        let size = self.logo.size_vec2();
        let size = size * ((area.width() - 2.0 * 16.0) / size.x);
        let at = Rect::from_min_size(pos2(area.left() + 16.0, area.top() + 18.0), size);
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(self.logo.id(), at, whole, egui::Color32::WHITE);
        let mut y = at.bottom() + 34.0;
        chrome::drag_handle(
            ui,
            Rect::from_min_max(area.min, pos2(area.right(), y)),
            "sidebar-drag",
        );
        for (page, icon, label) in PAGES {
            let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 46.0));
            let response = ui.interact(rect, ui.id().with(label), Sense::click());
            let painter = ui.painter();
            let ink = if self.page == page {
                style::highlight(painter, rect);
                style::INK
            } else {
                if response.hovered() {
                    painter.rect_filled(rect, 0.0, egui::Color32::from_white_alpha(16));
                }
                style::DIM
            };
            painter.text(
                pos2(left + 9.0, rect.center().y),
                Align2::CENTER_CENTER,
                icon,
                style::body(17.0),
                ink,
            );
            painter.text(
                pos2(left + 32.0, rect.center().y),
                Align2::LEFT_CENTER,
                label.to_uppercase(),
                style::head(24.0),
                ink,
            );
            response
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.go(page);
            }
            y += 48.0;
        }
        let version = concat!("v", env!("CARGO_PKG_VERSION"), " · GPL-3.0");
        let about = format!("{SUBTITLE}\n\n{ABOUT}\n{version}");
        let about = ui
            .painter()
            .layout(about, style::body(11.0), style::DIM, area.width() - 36.0);
        ui.painter().galley(
            pos2(left, area.bottom() - 14.0 - about.size().y),
            about,
            style::DIM,
        );
        self.runtime_picker(ui, y + 18.0);
    }

    /// Which runtime starts the game; the ones to come are listed too.
    fn runtime_picker(&mut self, ui: &mut egui::Ui, mut y: f32) {
        let area = ui.max_rect();
        let left = area.left() + 20.0;
        ui.painter().text(
            pos2(left, y),
            Align2::LEFT_TOP,
            "RUNTIME",
            style::head(17.0),
            style::PINK,
        );
        y += 24.0;
        for runtime in Runtime::ALL {
            let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 28.0));
            let available = runtime.available();
            let sense = if available {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(rect, ui.id().with(runtime.name()), sense);
            let chosen = runtime == self.config.runtime;
            let color = match (chosen, available) {
                (true, _) => style::TEXT,
                (_, true) => style::DIM,
                _ => style::DIM.gamma_multiply(0.55),
            };
            let dot = pos2(left + 6.0, rect.center().y);
            if chosen {
                ui.painter().circle_filled(dot, 4.0, style::PINK);
            } else {
                ui.painter()
                    .circle_stroke(dot, 4.0, egui::Stroke::new(1.0_f32, color));
            }
            let label = if available {
                runtime.name().to_owned()
            } else {
                format!("{} · coming soon", runtime.name())
            };
            ui.painter().text(
                pos2(left + 20.0, rect.center().y),
                Align2::LEFT_CENTER,
                &label,
                style::body(14.0),
                color,
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::RadioButton, available, &label)
            });
            if response.clicked() && !chosen {
                self.config.runtime = runtime;
                self.save_config();
            }
            y += 28.0;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let hint = |ui: &mut egui::Ui, keys: &[&str], text: &str| {
                ui.label(RichText::new(text).font(style::head(18.0)));
                for key in keys.iter().rev() {
                    style::key(ui, key);
                }
                ui.add_space(14.0);
            };
            if self.page == Page::Play {
                hint(ui, &["Enter"], "PLAY");
            } else {
                hint(ui, &["Enter"], "SELECT");
                if self.tab_names().len() > 1 {
                    hint(ui, &["Q", "E"], "TAB");
                }
                hint(ui, &["⏴", "⏵"], "CHANGE");
                hint(ui, &["⏶", "⏷"], "MOVE");
            }
            hint(ui, &["1-4"], "PAGE");
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.message)
                            .font(style::body(13.0))
                            .color(style::WARN),
                    )
                    .truncate(),
                )
                .on_hover_text(&self.message);
            });
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let title = PAGES.iter().find(|p| p.0 == self.page).map_or("", |p| p.2);
        ui.label(RichText::new(title.to_uppercase()).font(style::head(52.0)));
        let tabs = self.tab_names();
        if tabs.len() > 1 {
            ui.horizontal(|ui| {
                if style::key(ui, "LB  Q").clicked() {
                    self.turn_tab(-1);
                }
                for (n, name) in tabs.iter().enumerate() {
                    ui.add_space(10.0);
                    let on = n == self.tab;
                    let color = if on { style::TEXT } else { style::DIM };
                    let tab = ui.add(
                        egui::Label::new(
                            RichText::new(name.to_uppercase())
                                .font(style::head(26.0))
                                .color(color),
                        )
                        .sense(Sense::click()),
                    );
                    if on {
                        let y = tab.rect.bottom() + 2.0;
                        ui.painter().hline(
                            tab.rect.x_range(),
                            y,
                            egui::Stroke::new(3.0_f32, style::TEXT),
                        );
                    }
                    if tab.clicked() {
                        self.tab = n;
                        self.selected = 0;
                        self.scroll_to_selected = true;
                    }
                }
                ui.add_space(10.0);
                if style::key(ui, "E  RB").clicked() {
                    self.turn_tab(1);
                }
            });
        }
        ui.add_space(12.0);
    }

    /// The rows on the left, the selected one's explanation on the right.
    fn menu(&mut self, ui: &mut egui::Ui) {
        let rows = self.rows();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        if rows.is_empty() {
            ui.label(self.settings.problem().unwrap_or("Nothing here."));
            return;
        }
        let full = ui.available_size();
        let list = (full.x * 0.62).floor();
        let mut happened = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(list, full.y), Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt((self.page as u8, self.tab))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        for (n, row) in rows.iter().enumerate() {
                            let selected = n == self.selected;
                            let (response, event) =
                                style::row(ui, &row.label, &row.control, selected, row.flag);
                            if selected && self.scroll_to_selected {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() || response.dragged() {
                                self.selected = n;
                            }
                            if let Some(event) = event {
                                happened = Some((n, event));
                            }
                        }
                    });
            });
            ui.add_space(20.0);
            ui.vertical(|ui| detail(ui, &rows[self.selected]));
        });
        self.scroll_to_selected = false;
        if let Some((n, event)) = happened {
            self.apply(&rows[n].action, event);
        }
    }
}

fn detail(ui: &mut egui::Ui, row: &MenuRow) {
    egui::ScrollArea::vertical()
        .id_salt("detail")
        .auto_shrink(false)
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(RichText::new(row.label.to_uppercase()).font(style::head(30.0)))
                    .wrap(),
            );
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, style::PINK);
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(&row.about).size(15.0)).wrap());
            if let Some(warning) = &row.warning {
                ui.add_space(12.0);
                ui.add(
                    egui::Label::new(RichText::new(warning).size(14.0).color(style::WARN)).wrap(),
                );
            }
            ui.add_space(12.0);
            ui.add(
                egui::Label::new(
                    RichText::new(&row.footnote)
                        .size(12.5)
                        .color(style::TEXT.gamma_multiply(0.85)),
                )
                .wrap(),
            );
        });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        self.poll_updates();
        self.watch();
        self.settings.refresh(&self.data_home);
        self.keys(ctx);

        egui::SidePanel::left("pages")
            .exact_width(236.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ctx, |ui| self.sidebar(ui));
        let sky = ctx.available_rect();
        let animating = haze::Haze::animating(ctx, self.game_running());
        self.haze.paint(
            &ctx.layer_painter(egui::LayerId::background()),
            sky,
            &self.backdrop,
            animating,
        );
        egui::TopBottomPanel::bottom("hints")
            .show_separator_line(false)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(24, 12)))
            .show(ctx, |ui| self.footer(ui));
        egui::CentralPanel::default()
            .frame(Frame::NONE.inner_margin(Margin {
                left: 32,
                right: 24,
                top: 18,
                bottom: 0,
            }))
            .show(ctx, |ui| {
                let top = ui.max_rect().with_min_y(0.0).with_max_y(chrome::BAR);
                // the buttons sit at the right end of this strip
                chrome::drag_handle(ui, top, "bar-drag");
                if self.page == Page::Play {
                    self.front(ui);
                } else {
                    self.header(ui);
                    self.menu(ui);
                }
            });

        self.chrome.show(ctx);

        // the download's percentage, the game's exit and a settings.ini changed by the game
        self.update_notice(ctx);
        let mut wait = if self.job.is_some() { 100 } else { 1000 };
        if animating {
            wait = wait.min(haze::Haze::frame_time().as_millis() as u64);
        }
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}
