//! The window: the sidebar, the page frame, keyboard moves and background
//! work. The pages themselves are in `app/`.

pub mod chrome;
mod confirm;
mod controls;
mod focus;
mod glyphs;
mod graph;
mod haze;
mod history;
mod install;
mod logs;
mod music;
mod neon;
mod notes;
mod options;
pub mod pad;
mod play;
mod portwatch;
mod settings;
mod sharing;
mod sorting;
mod updates;

use crate::style::{self, Control, Event, Icon};
use eframe::egui::{
    self, Align, Align2, Frame, Key, Layout, Margin, Modifiers, Rect, RichText, Sense, pos2, vec2,
};
use glyphs::Prompt;
use launcher::{
    ABOUT, SUBTITLE,
    config::{self, Config},
    runtime::{Runtime, Vars, larp::env},
};
use pad::{Mode, Nav, Pad};
use std::{
    collections::HashSet,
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
    /// Dev flag: print what Play would run, and exit.
    pub print_launch: bool,
    /// Dev flag: show this mode's hints and ignore the pad.
    pub prompts: Option<Mode>,
}

pub struct Paths {
    pub config: PathBuf,
    pub state: PathBuf,
    pub share: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Play,
    Settings,
    Options,
    Controls,
    Install,
    History,
    Logs,
    PortWatch,
}

/// Each page with its sidebar icon; Play has none drawn, so a triangle.
const PAGES: [(Page, Option<Icon>, &str); 8] = [
    (Page::Play, None, "Play"),
    (Page::Settings, Some(Icon::Settings), "Game Settings"),
    (Page::Options, Some(Icon::Options), "Launch Options"),
    (Page::Controls, Some(Icon::Controls), "Controls"),
    (Page::Install, Some(Icon::Install), "Install"),
    (Page::History, Some(Icon::History), "Run History"),
    (Page::Logs, Some(Icon::Logs), "Logs"),
    (Page::PortWatch, Some(Icon::Watch), "Scoreboard"),
];

/// What a row changes.
enum Action {
    Setting(String),
    Launch(usize),
    /// The custom launch options editor.
    Custom,
    /// The editor for one variable's text value.
    Var(String),
    VodkaResolution,
    IntroMovies,
    GameMode,
    CrashLog,
    Install(install::Row),
    Controls(controls::Row),
    /// A recorded run, by when it started.
    Run(u64),
    /// A page on the web, opened in the browser.
    Open(String),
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
    /// Whether this row currently has a value to reset.
    can_reset: bool,
    /// A badge drawn after the label, such as PRIV, with what it means as its tooltip.
    lock: Option<String>,
    /// Optional in-page category heading, used by Game Settings.
    group: Option<String>,
}

enum PickFor {
    RuntimeDir,
    GameExe,
    InstallDir,
    Setting(String),
}

/// What background threads send back.
enum Done {
    Releases(Runtime, Result<install::Lists, String>),
    Installed(Result<PathBuf, String>),
    Vise(Result<String, String>),
    Picked(PickFor, Option<PathBuf>),
    Music(Result<Option<PathBuf>, String>),
    Watch(Result<launcher::portwatch::Report, String>),
    BuildWatch(Result<launcher::buildwatch::Report, String>),
    Community(Result<launcher::report::Community, String>),
    /// The report about to be shown, or why there is none.
    Disclosure(Result<String, String>),
    /// This PC, read for the recommendation.
    Hardware(launcher::report::Hardware),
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
    /// The runtime's folders found on this machine, newest first.
    builds: Vec<PathBuf>,
    /// The Proton builds found on this machine, newest name first.
    protons: Vec<PathBuf>,
    /// Recorded runs, newest first.
    runs: Vec<launcher::history::Run>,
    /// The run the others are compared against.
    pinned: Option<u64>,
    /// PortWatch's lists and BuildWatch's, each as last read, why its last
    /// read failed, and whether it is being read now. Each is kept apart, so
    /// one failing never hides the other.
    watch: Option<launcher::portwatch::Report>,
    watch_error: Option<String>,
    watching: bool,
    build_watch: Option<launcher::buildwatch::Report>,
    build_watch_error: Option<String>,
    build_watching: bool,
    /// What other players' shared runs came to, and the other sites' numbers,
    /// kept apart from the two trackers in the same way.
    community: Option<launcher::report::Community>,
    community_error: Option<String>,
    community_reading: bool,
    /// The one-time question, or the report shown for reading.
    disclosure: Option<sharing::Disclosure>,
    /// "Are You Sure?", before a greyed row's action is done anyway.
    confirm: Option<confirm::Confirm>,
    /// The greyed row (by place in the list) that Enter was pressed on once.
    armed: Option<usize>,
    /// This PC, read once when the recommendation needs it.
    pc: Option<launcher::report::Hardware>,
    pc_reading: bool,
    page: Page,
    /// The sidebar entry that has the focus, when the sidebar has it.
    side: Option<usize>,
    custom: Option<options::Editor>,
    tab: usize,
    selected: usize,
    scroll_to_selected: bool,
    settings: settings::Settings,
    collapsed_settings: HashSet<(usize, String)>,
    settings_search: String,
    settings_search_match: usize,
    /// How the list on show is sorted and filtered.
    view: sorting::View,
    controls: controls::Controls,
    play: play::Play,
    logs: logs::Logs,
    music: music::Music,
    install: install::Install,
    updates: updates::Updates,
    haze: haze::Haze,
    logo: egui::TextureHandle,
    sk_logo: egui::TextureHandle,
    game_logo: egui::TextureHandle,
    /// The neon line around it.
    neon: neon::Neon,
    /// The halo round the Play button.
    play_neon: neon::Neon,
    /// The keys or the pad were used last, not the mouse: Play is then selected.
    by_keys: bool,
    chrome: chrome::Chrome,
    pad: Pad,
    /// The stepped row the pad has unlocked for editing: (page, tab, row).
    editing: Option<(Page, usize, usize)>,
    /// The key pressed in this frame, before anything consumed it, for the log.
    typed: Option<String>,
    /// The config as last saved, to log what changed and why.
    saved: serde_json::Value,
    job: Option<Job>,
    dialog_open: bool,
    sender: mpsc::Sender<Done>,
    receiver: mpsc::Receiver<Done>,
    /// The footer's line: the last result or error.
    message: String,
}

/// A path with the home folder written `~`, where that means something.
fn short(path: &Path) -> String {
    match path.strip_prefix(config::home()) {
        Ok(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    }
}

/// "Found LARP at ~/x and GTA VI at ~/y", for what detection set.
fn found_message(runtime: Runtime, adopted: &config::Adopted) -> String {
    let mut found = Vec::new();
    if let Some(dir) = &adopted.runtime_dir {
        found.push(format!("{} at {}", runtime.name(), short(dir)));
    }
    if let Some(exe) = &adopted.game_exe {
        found.push(format!("GTA VI at {}", short(exe)));
    }
    format!("Found {}", found.join(" and "))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Paths, options: Options) -> Self {
        style::install(&cc.egui_ctx);
        let (mut config, problem) = config::load(&paths.config);
        let linux_env = config.runtime.linux_env(config.entry().dir.as_deref());
        let data_home = options.data_dir.clone().unwrap_or_else(|| {
            let dir = config.entry().dir.as_deref();
            config.runtime.data_home(dir, &linux_env)
        });
        // someone who already has LARP and the game keeps what they set
        let home = config::home();
        let builds = config.runtime.detect(&home);
        let adopted = config.adopt(&builds, &home, &linux_env);
        let mut message = problem.unwrap_or_default();
        if adopted != config::Adopted::default() {
            if let Err(error) = config::save(&paths.config, &config) {
                message = format!("Not saved: {error:#}");
            } else {
                message = found_message(config.runtime, &adopted);
            }
        }
        let page = match options.page.as_str() {
            "settings" => Page::Settings,
            "options" => Page::Options,
            "controls" => Page::Controls,
            "install" => Page::Install,
            "history" => Page::History,
            "logs" => Page::Logs,
            "portwatch" => Page::PortWatch,
            _ => Page::Play,
        };
        let (sender, receiver) = mpsc::channel();
        let install = install::Install::cached(&paths.state, config.runtime);
        let play_logo = config.play_logo;
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            paths,
            data_override: options.data_dir,
            config,
            linux_env,
            data_home,
            builds,
            protons: Vec::new(),
            runs: Vec::new(),
            pinned: None,
            watch: None,
            watch_error: None,
            watching: false,
            build_watch: None,
            build_watch_error: None,
            build_watching: false,
            community: None,
            community_error: None,
            community_reading: false,
            disclosure: None,
            confirm: None,
            armed: None,
            pc: None,
            pc_reading: false,
            page: Page::Play,
            side: None,
            custom: None,
            tab: 0,
            selected: 0,
            scroll_to_selected: false,
            settings: settings::Settings::default(),
            collapsed_settings: HashSet::new(),
            settings_search: String::new(),
            settings_search_match: 0,
            view: sorting::View::default(),
            controls: controls::Controls::default(),
            play: play::Play::default(),
            logs: logs::Logs::default(),
            music: music::Music::new(),
            install,
            updates: updates::Updates::default(),
            haze: haze::Haze::new(cc),
            logo: style::logo(&cc.egui_ctx),
            sk_logo: style::sk_logo(&cc.egui_ctx),
            game_logo: style::game_logo(&cc.egui_ctx, play_logo),
            neon: neon::Neon::new(&cc.egui_ctx, style::game_logo_file(play_logo)),
            play_neon: neon::Neon::new(&cc.egui_ctx, &neon::plate_picture(600, 144, 12)),
            by_keys: false,
            chrome: chrome::Chrome::default(),
            pad: Pad::new(&cc.egui_ctx, options.prompts),
            editing: None,
            typed: None,
            saved: serde_json::Value::Null,
            job: None,
            dialog_open: false,
            sender,
            receiver,
            message,
        };
        app.saved = serde_json::to_value(&app.config).unwrap_or_default();
        // adopting may have just named the folder
        if cfg!(windows) {
            app.follow_folder();
        }
        app.runs = launcher::history::load(&app.paths.state);
        app.watch = launcher::portwatch::load(&app.paths.state);
        app.build_watch = launcher::buildwatch::load(&app.paths.state);
        app.community = launcher::report::load(&app.paths.state);
        app.go(page);
        // those who share reports have already said yes to the collector
        if app.config.share_reports == Some(true) {
            app.fetch_community();
        }
        if !app.config.update_check_off {
            app.check_for_updates();
        }
        app
    }

    fn go(&mut self, page: Page) {
        if page != self.page {
            self.settings_search.clear();
            self.settings_search_match = 0;
        }
        self.page = page;
        self.armed = None;
        self.side = None;
        self.tab = 0;
        self.selected = 0;
        self.scroll_to_selected = true;
        if page == Page::Controls {
            self.read_controls();
        }
        if page == Page::Install {
            self.builds = self.config.runtime.detect(&config::home());
        }
        // the Play page shows the newest release's notes
        if page == Page::Install || page == Page::Play {
            self.fetch_releases(false);
        }
        // and PortWatch's news too
        if page == Page::PortWatch || page == Page::Play {
            self.fetch_watch();
        }
        // one may have been added or removed since
        if page == Page::Options || page == Page::Settings {
            self.protons = env::installed_protons(&config::home());
        }
    }

    /// Reads the player's env file and the data folder again. On Windows both
    /// are in the runtime's folder, so they change with it.
    fn follow_folder(&mut self) {
        let runtime = self.config.runtime;
        let dir = self.config.entry().dir.as_deref();
        self.linux_env = runtime.linux_env(dir);
        self.data_home = self
            .data_override
            .clone()
            .unwrap_or_else(|| runtime.data_home(dir, &self.linux_env));
    }

    #[track_caller]
    fn save_config(&mut self) {
        let site = std::panic::Location::caller();
        if self.game_running() {
            let now = serde_json::to_value(&self.config).unwrap_or_default();
            let mut changes = Vec::new();
            diff("", &self.saved, &now, &mut changes);
            changes.retain(|(name, ..)| guarded(name));
            if !changes.is_empty() {
                for (name, old, new) in changes {
                    self.log_change(&format!("Blocked (game running) {name}"), &old, &new, site);
                }
                if let Ok(config) = serde_json::from_value(self.saved.clone()) {
                    self.config = config;
                }
                self.message = GAME_RUNNING.to_owned();
                return;
            }
        }
        if cfg!(windows) {
            self.follow_folder();
        }
        if let Err(error) = config::save(&self.paths.config, &self.config) {
            self.message = format!("Not saved: {error:#}");
        }
        let now = serde_json::to_value(&self.config).unwrap_or_default();
        let mut changes = Vec::new();
        diff("", &self.saved, &now, &mut changes);
        for (name, old, new) in changes {
            self.log_change(&name, &old, &new, site);
        }
        self.saved = now;
    }

    /// What caused this frame's change: the last input event, or a warning
    /// that nothing did, with the place in the code that saved.
    fn cause(&self, site: &std::panic::Location) -> String {
        let now = self.ctx.input(|i| i.time);
        if let Some(what) = self.pad.moved(now) {
            return format!("Gamepad ({what})");
        }
        self.ctx.input(|i| {
            let key = self.typed.clone();
            if let Some(key) = key {
                format!("Keyboard ({key})")
            } else if i.pointer.any_down() || i.pointer.any_released() {
                "Mouse".to_owned()
            } else {
                format!("!! No Input (code path: {}:{})", site.file(), site.line())
            }
        })
    }

    /// The lines of a rewritten file that went away, and those that came.
    #[track_caller]
    fn log_file_change(&self, name: &str, old: &[u8], new: &[u8]) {
        let (old, new) = (String::from_utf8_lossy(old), String::from_utf8_lossy(new));
        let (a, b): (Vec<_>, Vec<_>) = (old.lines().collect(), new.lines().collect());
        let gone: Vec<_> = a.iter().filter(|l| !b.contains(l)).copied().collect();
        let came: Vec<_> = b.iter().filter(|l| !a.contains(l)).copied().collect();
        self.log_change(name, &gone.join("; "), &came.join("; "), std::panic::Location::caller());
    }

    /// The name of the selected row, for the log.
    fn page_row_name(&self) -> String {
        self.rows().get(self.selected).map_or_else(String::new, |row| row.label.clone())
    }

    /// One line in `settings-changes.log` (and on stderr) for a changed value.
    fn log_change(&self, name: &str, old: &str, new: &str, site: &std::panic::Location) {
        let tab = self.tab_names().get(self.tab).cloned().unwrap_or_default();
        let line = format!(
            "{} | {name} | {old} -> {new} | page {:?}, tab {tab:?} | {}",
            launcher::history::stamp_local(launcher::history::now()),
            self.page,
            self.cause(site)
        );
        eprintln!("setting changed: {line}");
        let log = self.paths.config.join("settings-changes.log");
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log) {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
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
                Done::Releases(runtime, result) => {
                    if runtime == self.config.runtime {
                        self.install.fetched(result);
                    }
                }
                Done::Watch(result) => self.watched(result),
                Done::BuildWatch(result) => self.build_watched(result),
                Done::Community(result) => self.community_read(result),
                Done::Disclosure(result) => self.disclosed(result),
                Done::Hardware(pc) => {
                    self.pc_reading = false;
                    self.pc = Some(pc);
                }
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
                Done::Music(result) => self.music.fetched(result),
                Done::Picked(what, path) => {
                    self.dialog_open = false;
                    if let Some(path) = path {
                        self.picked(what, path);
                    }
                }
            }
        }
    }

    fn all_rows(&self) -> Vec<MenuRow> {
        let mut rows = match self.page {
            Page::Play => Vec::new(),
            Page::Settings => self.setting_rows(),
            Page::Options => self.option_rows(),
            Page::Controls => self.control_rows(),
            Page::Install => self.install_rows(),
            Page::History => self.history_rows(),
            Page::Logs => Vec::new(),
            Page::PortWatch => self.watch_rows(),
        };
        if self.config.runtime == Runtime::Vodka
            && matches!(self.page, Page::Settings | Page::Options)
        {
            rows.iter_mut().for_each(options::reword_for_vodka);
        }
        if self.game_running() {
            rows = rows.into_iter().map(locked_row).collect();
        }
        rows
    }

    fn rows(&self) -> Vec<MenuRow> {
        self.all_rows()
            .into_iter()
            .filter(|row| {
                self.page != Page::Settings
                    || row.group.as_ref().is_none_or(|group| {
                        !self.collapsed_settings.contains(&(self.tab, group.clone()))
                    })
            })
            .collect()
    }

    #[track_caller]
    fn apply(&mut self, action: &Action, event: Event) {
        if blocks(self.game_running(), action) {
            self.message = GAME_RUNNING.to_owned();
            let name = format!("Blocked (game running) {}", self.page_row_name());
            self.log_change(&name, "-", "-", std::panic::Location::caller());
            return;
        }
        match action {
            Action::Setting(key) => self.change_setting(key, event),
            Action::VodkaResolution => self.change_vodka_resolution(event),
            Action::Launch(option) => self.change_option(*option, event),
            Action::Custom if matches!(event, Event::Activate) => {
                self.custom = Some(options::Editor::default())
            }
            Action::Custom => {}
            Action::Var(name) if matches!(event, Event::Activate) => self.edit_var(name),
            Action::Var(name) if matches!(event, Event::Reset) => {
                let entry = self.config.entry_mut();
                entry.launch.remove(name);
                entry.custom.remove(name);
                self.save_config();
            }
            Action::Var(_) => {}
            Action::IntroMovies => {
                let entry = self.config.entry_mut();
                entry.skip_intro = !matches!(event, Event::Reset) && !entry.skip_intro;
                self.save_config();
            }
            Action::GameMode if matches!(event, Event::Reset) => self.reset_wrapper(false),
            Action::CrashLog if matches!(event, Event::Reset) => self.reset_wrapper(true),
            Action::GameMode => self.toggle_wrapper(false),
            Action::CrashLog => self.toggle_wrapper(true),
            Action::Install(row) => self.change_install(*row, event),
            Action::Controls(row) => self.change_control(*row, event),
            Action::Run(started) => self.change_run(*started, event),
            Action::Open(link) => self.open_link(link, event),
        }
    }

    fn tab_names(&self) -> Vec<String> {
        match self.page {
            Page::Settings => self.settings.tabs(),
            Page::Controls => self.controls.tabs(),
            Page::History => vec!["Runs".to_owned(), "Graph".to_owned()],
            Page::Logs => self
                .log_files()
                .iter()
                .map(|(name, _)| (*name).to_owned())
                .collect(),
            Page::PortWatch => self
                .watch_tabs()
                .iter()
                .map(|tab| tab.name().to_owned())
                .collect(),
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

    /// The keyboard as actions; true when a key or the mouse was used at all.
    fn keys(ctx: &egui::Context, music_focused: bool) -> (Vec<Nav>, bool) {
        let used = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { pressed: true, .. }
                )
            })
        });
        let pressed = |key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let mut navs = Vec::new();
        for (n, key) in [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::Num6,
            Key::Num7,
            Key::Num8,
        ]
        .into_iter()
        .enumerate()
        {
            if pressed(key) {
                navs.push(Nav::Page(n));
            }
        }
        for (keys, nav) in [
            (&[Key::Escape][..], Nav::Back),
            (&[Key::Q, Key::PageUp], Nav::TabPrev),
            (&[Key::E, Key::PageDown], Nav::TabNext),
            (&[Key::ArrowUp], Nav::Up),
            (&[Key::ArrowDown], Nav::Down),
            (&[Key::ArrowLeft], Nav::Left),
            (&[Key::ArrowRight], Nav::Right),
            (&[Key::Delete, Key::Backspace], Nav::Reset),
            (&[Key::Enter], Nav::Select),
        ] {
            if music_focused && matches!(nav, Nav::Left | Nav::Right | Nav::Reset | Nav::Select) {
                continue;
            }
            // every key is consumed, so no `any`
            let mut on = false;
            for key in keys {
                on |= pressed(*key);
            }
            if on {
                navs.push(nav);
            }
        }
        (navs, used)
    }

    /// The sidebar entry of the page shown.
    fn page_entry(&self) -> usize {
        PAGES.iter().position(|p| p.0 == self.page).unwrap_or(0)
    }

    /// What keyboard and pad share: the same action does the same thing.
    fn navigate(&mut self, nav: Nav) {
        self.by_keys = true;
        if self.pad_lock(nav) {
            return;
        }
        // only a second Enter on the same greyed row goes ahead
        if nav != Nav::Select {
            self.armed = None;
        }
        match nav {
            Nav::Page(n) => return self.go(PAGES[n].0),
            Nav::PagePrev | Nav::PageNext => {
                let by = if nav == Nav::PagePrev {
                    PAGES.len() - 1
                } else {
                    1
                };
                return self.go(PAGES[(self.page_entry() + by) % PAGES.len()].0);
            }
            // LB and RB lead back into the page, and turn its tab
            Nav::TabPrev | Nav::TabNext if self.side.is_some() => self.side = None,
            _ if self.side.is_some() => return self.in_sidebar(nav),
            _ => {}
        }
        let rows = self.rows();
        if focus::leaves_page(nav, rows.get(self.selected).map(|r| &r.control)) {
            self.side = Some(self.page_entry());
            return;
        }
        match nav {
            Nav::Select if self.page == Page::Play => self.play_or_set_up(),
            _ if self.page == Page::Play => {}
            Nav::TabPrev => self.turn_tab(-1),
            Nav::TabNext => self.turn_tab(1),
            Nav::Up | Nav::Down | Nav::Left | Nav::Right | Nav::Select | Nav::Reset => {
                self.in_rows(nav)
            }
            _ => {}
        }
    }

    /// The pad edit lock. A stepped row (slider or pick) ignores Left and Right
    /// until A unlocks it; B, any other move, or losing focus locks it again.
    /// Returns whether the press is used up here. The keyboard is not locked.
    fn pad_lock(&mut self, nav: Nav) -> bool {
        let key = (self.page, self.tab, self.selected);
        if self.pad.mode() != Mode::Pad || self.side.is_some() || self.page == Page::Play {
            self.editing = None;
            return false;
        }
        let rows = self.rows();
        let control = rows.get(self.selected).map(|row| &row.control);
        // every row that changes a setting, not only sliders and picks
        let stepped = rows.get(self.selected).is_some_and(|row| locked(&row.action));
        let open = stepped && self.editing == Some(key);
        match nav {
            Nav::Left | Nav::Right if stepped && !open => !focus::leaves_page(nav, control),
            Nav::Reset if stepped && !open => true,
            Nav::Select if stepped && !open => {
                self.editing = Some(key);
                true
            }
            Nav::Back if open => {
                self.editing = None;
                true
            }
            Nav::Left | Nav::Right | Nav::Select | Nav::Reset => false,
            _ => {
                self.editing = None;
                false
            }
        }
    }

    /// A press while the sidebar has the focus.
    fn in_sidebar(&mut self, nav: Nav) {
        let items = focus::items();
        let at = self.side.unwrap_or(0).min(items.len() - 1);
        match focus::in_sidebar(at, items.len(), nav) {
            focus::Move::To(entry) => self.side = Some(entry),
            focus::Move::Page => self.side = None,
            focus::Move::Choose => match items[at] {
                focus::Item::Page(page) if page == self.page => self.side = None,
                focus::Item::Page(page) => self.go(page),
                focus::Item::Runtime(runtime) => self.set_runtime(runtime),
            },
            focus::Move::Nothing => {}
        }
    }

    fn set_runtime(&mut self, runtime: Runtime) {
        if runtime == self.config.runtime {
            return;
        }
        // a download or the running game belongs to the runtime it began with
        if self.job.is_some() || self.game_running() {
            self.message = "Wait for the download or the game to finish first.".to_owned();
            return;
        }
        self.config.runtime = runtime;
        self.follow_folder();
        let home = config::home();
        self.builds = runtime.detect(&home);
        self.config.adopt(&self.builds, &home, &self.linux_env);
        self.install = install::Install::cached(&self.paths.state, runtime);
        self.settings = settings::Settings::default();
        self.controls = controls::Controls::default();
        self.play = play::Play::default();
        self.message.clear();
        self.save_config();
        self.go(self.page);
    }

    /// Moving through the rows, and changing the selected one.
    fn in_rows(&mut self, nav: Nav) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        self.selected = self.selected.min(last);
        let event = match nav {
            Nav::Up => {
                self.selected = self.selected.checked_sub(1).unwrap_or(last);
                self.scroll_to_selected = true;
                return;
            }
            Nav::Down => {
                self.selected = if self.selected == last {
                    0
                } else {
                    self.selected + 1
                };
                self.scroll_to_selected = true;
                return;
            }
            Nav::Left => Event::Step(-1),
            Nav::Right => Event::Step(1),
            Nav::Reset => Event::Reset,
            // Enter or A on a greyed row: first it explains, the second press goes ahead
            _ if matches!(rows[self.selected].control, Control::Greyed { .. }) => {
                if self.armed.take() != Some(self.selected) {
                    self.armed = Some(self.selected);
                    return;
                }
                Event::Activate
            }
            _ => Event::Activate,
        };
        self.apply(&rows[self.selected].action, event);
    }

    /// Keyboard and pad input for this frame.
    fn input(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.focused) {
            self.editing = None;
        }
        if self.disclosure.is_some() {
            // only its own buttons; the page behind is not reached
            return self.disclosure_input(ctx);
        }
        if self.confirm.is_some() {
            return self.confirm_input(ctx);
        }
        if self.custom.is_some() {
            // the editor's text fields own the keyboard; B closes it
            let (focused, now) = ctx.input(|i| (i.focused, i.time));
            if self
                .pad
                .poll(focused, self.game_running(), now)
                .contains(&Nav::Back)
            {
                self.custom = None;
            }
            return;
        }
        if self.controls.capturing() {
            // the keys were taken in `raw_input_hook`; only the pad is left
            let (focused, now) = ctx.input(|i| (i.focused, i.time));
            let navs = self.pad.poll(focused, self.game_running(), now);
            return self.capture_pad(&navs);
        }
        if matches!(self.page, Page::Settings | Page::Controls)
            && ctx.memory(|memory| memory.has_focus(egui::Id::new("settings-search")))
        {
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
                let matches = self.settings_search_matches();
                if matches.len() > 1 {
                    self.settings_search_match = (self.settings_search_match + 1) % matches.len();
                    self.jump_to_setting();
                }
            }
            return;
        }
        if ctx.memory(|memory| memory.has_focus(egui::Id::new("list-filter"))) {
            // typing a filter; the keys are for the text
            return;
        }
        let music_focused = self.music.has_focus(ctx);
        let (mut navs, used_keyboard) = Self::keys(ctx, music_focused);
        if used_keyboard {
            self.pad.used_keyboard();
        }
        let (focused, now) = ctx.input(|i| (i.focused, i.time));
        navs.extend(self.pad.poll(focused, self.game_running(), now));
        for nav in navs {
            self.navigate(nav);
        }
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let painter = ui.painter();
        let area = ui.max_rect();
        painter.rect_filled(area, 0.0, style::PLUM);
        let left = area.left() + 20.0;
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        let size = self.logo.size_vec2();
        let size = size * (196.0 / size.x);
        // it starts at the very top of the window, so the leek's head stands
        // out above the frame. The drawn art, not the picture around it, is
        // centred: it sits 3.5 pixels left of the picture's middle
        let at = Rect::from_min_size(
            pos2(
                area.center().x - size.x * (302.5 / 612.0),
                area.top() - chrome::HEADROOM,
            ),
            size,
        );
        let mut over = painter.clone();
        over.set_clip_rect(ui.ctx().content_rect());
        over.image(self.logo.id(), at, whole, egui::Color32::WHITE);
        let mut y = at.bottom() + 16.0;
        chrome::drag_handle(
            ui,
            Rect::from_min_max(area.min, pos2(area.right(), y)),
            "sidebar-drag",
        );
        for (n, (page, icon, label)) in PAGES.into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), 37.0));
            let response = ui.interact(rect, ui.id().with(label), Sense::click());
            let painter = ui.painter();
            let current = self.page == page;
            let ink = if self.side == Some(n) || (current && self.side.is_none()) {
                style::highlight(painter, rect);
                style::INK
            } else if current {
                // the page shown, while the focus is on another entry
                painter.rect_filled(
                    Rect::from_min_size(rect.min, vec2(4.0, rect.height())),
                    0.0,
                    style::PINK,
                );
                style::TEXT
            } else {
                if response.hovered() {
                    painter.rect_filled(rect, 0.0, egui::Color32::from_white_alpha(16));
                }
                style::DIM
            };
            let mark = pos2(left + 9.0, rect.center().y);
            match icon {
                Some(icon) => style::icon(painter, icon, mark, 22.0, ink),
                None => {
                    painter.text(mark, Align2::CENTER_CENTER, "▶", style::body(27.0), ink);
                }
            }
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
            y += 39.0;
        }
        let version = concat!("v", env!("CARGO_PKG_VERSION"), " · GPL-3.0");
        // "own team" wraps together, so no word is left on a line by itself
        let team = ABOUT.replace("own team", "own\u{a0}team");
        let about = format!("{SUBTITLE}\n\n{team}\n{version}");
        // narrower than the sidebar, to leave the corner to the author's mark
        let about = ui
            .painter()
            .layout(about, style::body(11.0), style::DIM, area.width() - 60.0);
        ui.painter().galley(
            pos2(left, area.bottom() - 14.0 - about.size().y),
            about,
            style::DIM,
        );
        // the author's mark, in the corner beside the version
        let mark = self.sk_logo.size_vec2();
        let mark = mark * (14.0 / mark.y);
        let mark = Rect::from_min_size(area.right_bottom() - vec2(18.0, 14.0) - mark, mark);
        ui.painter()
            .image(self.sk_logo.id(), mark, whole, style::PINK);
        self.runtime_picker(ui, y + 12.0);
    }

    /// Which runtime starts the game.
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
            let response = ui.interact(rect, ui.id().with(runtime.name()), Sense::click());

            let chosen = runtime == self.config.runtime;
            let focused = self.side.is_some()
                && self.side
                    == focus::items()
                        .iter()
                        .position(|i| *i == focus::Item::Runtime(runtime));
            if focused {
                style::highlight(ui.painter(), rect);
            }
            let color = match chosen {
                _ if focused => style::INK,
                true => style::TEXT,
                false => style::DIM,
            };
            let dot = pos2(left + 6.0, rect.center().y);
            if chosen {
                ui.painter().circle_filled(
                    dot,
                    4.0,
                    if focused { style::INK } else { style::PINK },
                );
            } else {
                ui.painter()
                    .circle_stroke(dot, 4.0, egui::Stroke::new(1.0_f32, color));
            }
            ui.painter().text(
                pos2(left + 20.0, rect.center().y),
                Align2::LEFT_CENTER,
                runtime.name(),
                style::body(14.0),
                color,
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::RadioButton, true, runtime.name())
            });
            if response.clicked() {
                self.set_runtime(runtime);
            }
            y += 28.0;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        let mode = self.pad.mode();
        // the row the hints are about
        let row = (self.side.is_none() && self.page != Page::Play)
            .then(|| self.rows().into_iter().nth(self.selected))
            .flatten();
        let can_reset = row.as_ref().is_some_and(|row| row.can_reset);
        let stepped = row.as_ref().is_some_and(|row| locked(&row.action));
        // a binding row, and whether it takes another key
        let binding = match row.map(|row| row.control) {
            Some(Control::Keys { add, .. }) => Some(add),
            _ => None,
        };
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let hint = |ui: &mut egui::Ui, prompt: Prompt, text: &str| {
                let chips = prompt.chips(mode);
                if chips.is_empty() {
                    return;
                }
                ui.label(RichText::new(text).font(style::head(18.0)));
                for chip in chips.iter().rev() {
                    glyphs::chip(ui, *chip);
                }
                ui.add_space(14.0);
            };
            if self.controls.capturing() {
                hint(ui, Prompt::Back, "CANCEL");
                hint(ui, Prompt::Reset, "NO KEY");
                return;
            }
            if self.side.is_some() {
                hint(ui, Prompt::Select, "SELECT");
                hint(ui, Prompt::Move, "MOVE");
            } else if self.page == Page::Play {
                hint(ui, Prompt::Play, "PLAY");
                hint(ui, Prompt::Back, "SIDEBAR");
            } else if (self.page == Page::History && self.tab == 1) || self.page == Page::Logs {
                // the graph and the logs are for the mouse and the scroll wheel; there is nothing to move through
                hint(ui, Prompt::Back, "SIDEBAR");
                hint(ui, Prompt::Tabs, "TAB");
            } else {
                let key = (self.page, self.tab, self.selected);
                let (stepped, open) = (stepped, self.editing == Some(key));
                let select = match (binding.is_some(), stepped, open) {
                    (true, _, _) => "CHANGE",
                    (_, true, false) if mode == Mode::Pad => "PRESS TO CHANGE",
                    (_, true, true) if mode == Mode::Pad => "CHANGING",
                    _ => "SELECT",
                };
                hint(ui, Prompt::Select, select);
                hint(ui, Prompt::Back, "SIDEBAR");
                if self.tab_names().len() > 1 {
                    hint(ui, Prompt::Tabs, "TAB");
                }
                match binding {
                    Some(true) => hint(ui, Prompt::AddKey, "ADD KEY"),
                    Some(false) => {}
                    None if !matches!(self.page, Page::History | Page::PortWatch) => {
                        hint(ui, Prompt::Change, "CHANGE")
                    }
                    None => {}
                }
                hint(ui, Prompt::Move, "MOVE");
                if can_reset {
                    hint(ui, Prompt::Reset, "RESET");
                }
            }
            hint(ui, Prompt::Page, "PAGE");
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&self.message)
                            .font(style::body(13.0))
                            .color(style::WARN),
                    )
                    .truncate(),
                );
            });
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        let title = PAGES.iter().find(|p| p.0 == self.page).map_or("", |p| p.2);
        ui.label(RichText::new(title.to_uppercase()).font(style::head(52.0)));
        let tabs = self.tab_names();
        if !tabs.is_empty() {
            let mode = self.pad.mode();
            // the row is as tall as the tab labels, so the chips centre on them
            ui.scope(|ui| {
                ui.spacing_mut().interact_size.y = 34.0;
                ui.horizontal(|ui| {
                    // many tabs still have to fit the smallest window
                    let gap = if tabs.len() > 6 { 5.0 } else { 10.0 };
                    if tabs.len() > 1 {
                        for &chip in Prompt::TabPrev.chips(mode) {
                            if glyphs::chip(ui, chip).clicked() {
                                self.turn_tab(-1);
                            }
                        }
                    }
                    for (n, name) in tabs.iter().enumerate() {
                        ui.add_space(gap);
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
                    ui.add_space(gap);
                    if tabs.len() > 1 {
                        for &chip in Prompt::TabNext.chips(mode) {
                            if glyphs::chip(ui, chip).clicked() {
                                self.turn_tab(1);
                            }
                        }
                    }
                });
            });
        }
        if matches!(self.page, Page::Settings | Page::Controls) {
            ui.add_space(12.0);
            let search_name = if self.page == Page::Settings {
                "Search Settings"
            } else {
                "Search Controls"
            };
            let matches = self.settings_search_matches();
            let mut search_changed = false;
            let mut advance = false;
            ui.horizontal(|ui| {
                let search = Frame::new()
                    .fill(egui::Color32::from_black_alpha(20))
                    .stroke(egui::Stroke::new(1.0_f32, style::DIM.gamma_multiply(0.65)))
                    .corner_radius(6.0)
                    .inner_margin(Margin::symmetric(9, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (rect, icon) =
                                ui.allocate_exact_size(vec2(18.0, 20.0), Sense::click());
                            style::icon(
                                ui.painter(),
                                Icon::Search,
                                rect.center(),
                                18.0,
                                style::TEXT,
                            );
                            if icon.on_hover_text(search_name).clicked() {
                                ui.memory_mut(|memory| {
                                    memory.request_focus(egui::Id::new("settings-search"))
                                });
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.settings_search)
                                    .id(egui::Id::new("settings-search"))
                                    .font(style::body(16.0))
                                    .desired_width(174.0)
                                    .return_key(None)
                                    .frame(false),
                            )
                            .on_hover_text(search_name)
                        })
                        .inner
                    })
                    .inner;
                search_changed = search.changed();
                if !self.settings_search.trim().is_empty() {
                    let count = matches.len();
                    let status = if count == 0 {
                        "No Matches".to_owned()
                    } else {
                        format!(
                            "{} / {}",
                            self.settings_search_match.min(count - 1) + 1,
                            count
                        )
                    };
                    ui.label(
                        RichText::new(status)
                            .font(style::body(14.0))
                            .color(style::DIM),
                    );
                    if count > 1
                        && ui
                            .add(
                                egui::Label::new(
                                    RichText::new("NEXT")
                                        .font(style::head(18.0))
                                        .color(style::TEXT),
                                )
                                .sense(Sense::click()),
                            )
                            .on_hover_text("Find the next matching setting")
                            .clicked()
                    {
                        advance = true;
                    }
                }
                ui.add_space(20.0);
                let groups: HashSet<String> = if self.page != Page::Settings {
                    HashSet::new()
                } else {
                    self
                    .all_rows()
                    .into_iter()
                    .filter_map(|row| row.group)
                    .collect()
                };
                if !groups.is_empty() {
                    let folded = groups
                        .iter()
                        .filter(|group| self.collapsed_settings.contains(&(self.tab, (*group).clone())))
                        .count();
                    // both stay in view; one that has nothing to do is dimmed
                    for (label, expand, tip) in [
                        ("EXPAND ALL", true, "Show every section on this tab"),
                        ("COLLAPSE ALL", false, "Hide every section on this tab"),
                    ] {
                        let useful = if expand { folded > 0 } else { folded < groups.len() };
                        let color = if useful { style::TEXT } else { style::DIM.gamma_multiply(0.6) };
                        let response = ui
                            .add(
                                egui::Label::new(
                                    RichText::new(label).font(style::head(18.0)).color(color),
                                )
                                .sense(if useful { Sense::click() } else { Sense::hover() }),
                            )
                            .on_hover_text(if useful {
                                tip.to_owned()
                            } else if expand {
                                "Every section on this tab is already shown".to_owned()
                            } else {
                                "Every section on this tab is already hidden".to_owned()
                            });
                        if useful && response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            for group in &groups {
                                let key = (self.tab, group.clone());
                                if expand {
                                    self.collapsed_settings.remove(&key);
                                } else {
                                    self.collapsed_settings.insert(key);
                                }
                            }
                            self.selected = 0;
                            self.armed = None;
                        }
                        ui.add_space(8.0);
                    }
                }
            });
            if search_changed {
                self.settings_search_match = 0;
                self.jump_to_setting();
            } else if advance && !matches.is_empty() {
                self.settings_search_match = (self.settings_search_match + 1) % matches.len();
                self.jump_to_setting();
            }
        }
        self.sort_bar(ui);
        ui.add_space(12.0);
    }

    /// Search the settings currently available on both tabs, including folded sections.
    fn settings_search_matches(&mut self) -> Vec<(usize, usize)> {
        let query = self.settings_search.trim().to_lowercase();
        if query.is_empty() {
            return Vec::new();
        }
        let original_tab = self.tab;
        let mut matches = Vec::new();
        for tab in 0..self.tab_names().len() {
            self.tab = tab;
            matches.extend(
                self.all_rows()
                    .iter()
                    .enumerate()
                    .filter_map(|(index, row)| {
                        row.label
                            .to_lowercase()
                            .contains(&query)
                            .then_some((tab, index))
                    }),
            );
        }
        self.tab = original_tab;
        matches
    }

    fn jump_to_setting(&mut self) {
        let matches = self.settings_search_matches();
        let Some(&(tab, index)) = matches.get(self.settings_search_match) else {
            return;
        };
        self.tab = tab;
        let rows = self.all_rows();
        if let Some(group) = &rows[index].group {
            self.collapsed_settings.remove(&(tab, group.clone()));
        }
        self.selected = rows[..index]
            .iter()
            .filter(|row| {
                row.group
                    .as_ref()
                    .is_none_or(|group| !self.collapsed_settings.contains(&(tab, group.clone())))
            })
            .count();
        self.side = None;
        self.armed = None;
        self.scroll_to_selected = true;
    }

    /// The rows on the left, the selected one's explanation on the right.
    fn menu(&mut self, ui: &mut egui::Ui) {
        if self.page == Page::History && self.tab == 1 && !self.runs.is_empty() {
            self.history_graph(ui);
            return;
        }
        let all_rows = self.all_rows();
        let mut rows = self.rows();
        self.selected = self.selected.min(rows.len().saturating_sub(1));
        if self.armed == Some(self.selected)
            && let Some(row) = rows.get_mut(self.selected)
        {
            let press = match self.pad.mode() {
                Mode::Keyboard => "Press Enter Again To Do It Anyway.",
                Mode::Pad => "Press A Again To Do It Anyway.",
            };
            row.warning = Some(match row.warning.take() {
                Some(why) => format!("{why}\n\n{press}"),
                None => press.to_owned(),
            });
        }
        if all_rows.is_empty() {
            let why = match self.page {
                _ if self.view.filtering() && self.sort_context().is_some() => {
                    "Nothing matches the filters. Press Clear Filters above to see every row."
                }
                Page::PortWatch => self.watch_empty(),
                Page::History => {
                    "No runs recorded yet. Press Play, and the run is listed here once the game closes."
                }
                _ => self.settings.problem().unwrap_or("Nothing here."),
            };
            ui.label(why);
            return;
        }
        let full = ui.available_size();
        // two runs side by side need the room
        let share = if self.page == Page::History {
            0.5
        } else if self.page == Page::PortWatch {
            0.55
        } else {
            0.62
        };
        let list = (full.x * share).floor();
        let mut happened = None;
        let mut toggle_group = None;
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(list, full.y), Layout::top_down(Align::Min), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt((self.page as u8, self.tab))
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let mut visible_n = 0;
                        let mut start = 0;
                        while start < all_rows.len() {
                            let group = all_rows[start].group.clone();
                            let mut end = start + 1;
                            while end < all_rows.len() && all_rows[end].group == group {
                                end += 1;
                            }
                            let foldable = self.page == Page::Settings && group.is_some();
                            let collapsed = foldable
                                && group.as_ref().is_some_and(|group| {
                                    self.collapsed_settings.contains(&(self.tab, group.clone()))
                                });
                            // 1 while the section is shown, 0 once it is folded
                            let mut open = 1.0;
                            let mut fold_id = egui::Id::NULL;
                            if let Some(group) = &group {
                                fold_id = egui::Id::new(("fold", self.page as u8, self.tab, group));
                                if foldable {
                                    open = ui.ctx().animate_bool_with_time(fold_id, !collapsed, FOLD_SECONDS);
                                }
                                ui.add_space(13.0);
                                let heading = ui
                                    .horizontal(|ui| {
                                        let heading = ui.add(
                                            egui::Label::new(
                                                RichText::new(style::title_case(group))
                                                    .font(style::head(18.0))
                                                    .color(style::TEXT),
                                            )
                                            .sense(if foldable { Sense::click() } else { Sense::hover() }),
                                        );
                                        if !foldable {
                                            return heading;
                                        }
                                        let (rect, arrow) =
                                            ui.allocate_exact_size(vec2(12.0, 18.0), Sense::click());
                                        // a triangle that turns from pointing right to pointing down
                                        let (sin, cos) = (open * std::f32::consts::FRAC_PI_2).sin_cos();
                                        let points = [(-3.0_f32, -5.0_f32), (-3.0, 5.0), (4.0, 0.0)]
                                            .map(|(x, y)| rect.center() + vec2(x * cos - y * sin, x * sin + y * cos))
                                            .to_vec();
                                        ui.painter().add(egui::Shape::convex_polygon(
                                            points,
                                            style::TEXT,
                                            egui::Stroke::NONE,
                                        ));
                                        heading.union(arrow)
                                    })
                                    .inner;
                                if foldable
                                    && heading
                                        .on_hover_text(if collapsed {
                                            "Expand section"
                                        } else {
                                            "Collapse section"
                                        })
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    toggle_group = Some((group.clone(), collapsed));
                                }
                                ui.add_space(3.0);
                            }
                            if open >= 1.0 {
                                let top = ui.cursor().top();
                                for row in &all_rows[start..end] {
                                    self.draw_row(ui, row, true, &mut visible_n, &mut happened);
                                }
                                let height = ui.cursor().top() - top;
                                ui.ctx().data_mut(|d| d.insert_temp(fold_id.with("height"), height));
                            } else if open > 0.0 {
                                // sliding: the rows are drawn at full size and cut off
                                // by the height reached so far, and cannot be pressed
                                let known: Option<f32> = ui.ctx().data(|d| d.get_temp(fold_id.with("height")));
                                let guess = known.unwrap_or(44.0 * (end - start) as f32);
                                let eased = open * open * (3.0 - 2.0 * open);
                                let origin = ui.cursor().min;
                                let width = ui.available_width();
                                let cut = Rect::from_min_size(origin, vec2(width, guess * eased));
                                let mut child = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(Rect::from_min_size(origin, vec2(width, 10_000.0)))
                                        .layout(Layout::top_down(Align::Min)),
                                );
                                child.set_clip_rect(cut.intersect(ui.clip_rect()));
                                child.set_opacity(open);
                                for row in &all_rows[start..end] {
                                    self.draw_row(&mut child, row, false, &mut visible_n, &mut happened);
                                }
                                let natural = child.min_rect().height();
                                ui.ctx().data_mut(|d| d.insert_temp(fold_id.with("height"), natural));
                                ui.allocate_rect(cut, Sense::hover());
                            }
                            start = end;
                        }
                    });
            });
            ui.add_space(20.0);
            ui.vertical(|ui| {
                if !rows.is_empty() {
                    match self.page {
                        Page::Controls => self.controls_detail(ui, &rows[self.selected]),
                        Page::History => self.history_detail(ui),
                        _ => detail(ui, &rows[self.selected]),
                    }
                }
            });
        });
        self.scroll_to_selected = false;
        if let Some((group, collapsed)) = toggle_group {
            let key = (self.tab, group);
            if collapsed {
                self.collapsed_settings.remove(&key);
            } else {
                self.collapsed_settings.insert(key);
            }
            self.selected = 0;
            self.armed = None;
            ui.ctx().request_repaint();
        }
        if let Some((n, event)) = happened {
            self.apply(&rows[n].action, event);
        }
    }
}

/// How long a section takes to fold or unfold.
const FOLD_SECONDS: f32 = 0.14;

impl App {
    /// One row of the list. `live` rows can be selected and pressed and take
    /// the next place in the numbering; the rows of a section on its way in or
    /// out are only drawn.
    fn draw_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &MenuRow,
        live: bool,
        visible_n: &mut usize,
        happened: &mut Option<(usize, Event)>,
    ) {
        if !live {
            style::row(ui, &row.label, &row.control, false, row.flag, row.can_reset, row.lock.as_deref());
            return;
        }
        let n = *visible_n;
        *visible_n += 1;
        let selected = n == self.selected;
        let (response, event) = style::row(
            ui,
            &row.label,
            &row.control,
            selected && self.side.is_none(),
            row.flag,
            row.can_reset,
            row.lock.as_deref(),
        );
        if selected && self.scroll_to_selected {
            response.scroll_to_me(None);
        }
        if selected && self.editing == Some((self.page, self.tab, n)) {
            // unlocked for editing: the theme's pink around the selected row
            ui.painter().rect_stroke(
                response.rect,
                0.0,
                egui::Stroke::new(3.0_f32, style::PINK),
                egui::StrokeKind::Inside,
            );
        }
        if response.clicked() || response.dragged() {
            self.selected = n;
            self.armed = None;
        }
        if let Some(event) = event {
            *happened = Some((n, event));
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
    /// Nothing behind the panels: the strip above the frame is see-through.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.typed = raw_input.events.iter().find_map(|e| match e {
            egui::Event::Key { key, pressed: true, .. } => Some(format!("{key:?}")),
            egui::Event::Text(_) => Some("text".to_owned()),
            _ => None,
        });
        chrome::release_after_grab(ctx, raw_input);
        self.capture_input(raw_input);
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive();
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            self.by_keys = false;
        }
        self.poll_updates();
        self.watch();
        self.update_music();
        self.settings.refresh(&self.data_home);
        self.input(ctx);
        self.watch_controls(ctx);

        // the frame starts below this; only the leek reaches into it
        egui::TopBottomPanel::top("headroom")
            .exact_height(chrome::HEADROOM)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ctx, |_| {});
        egui::SidePanel::left("pages")
            .exact_width(236.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ctx, |ui| self.sidebar(ui));
        let sky = ctx.available_rect();
        let animating = haze::Haze::animating(ctx);
        let painter = ctx.layer_painter(egui::LayerId::background());
        self.haze.paint(&painter, sky, animating);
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
                let top = ui
                    .max_rect()
                    .with_min_y(chrome::HEADROOM)
                    .with_max_y(chrome::HEADROOM + chrome::BAR);
                // the buttons sit at the right end of this strip
                chrome::drag_handle(ui, top, "bar-drag");
                if self.page == Page::Play {
                    self.front(ui);
                } else {
                    self.header(ui);
                    if self.page == Page::History {
                        self.history_summary(ui);
                    }
                    if self.page == Page::Logs {
                        self.logs(ui);
                    } else {
                        self.menu(ui);
                    }
                }
            });

        // the page dims while the sidebar has the focus
        let dim = ctx.animate_bool_with_time("sidebar-dim".into(), self.side.is_some(), 0.12);
        if dim > 0.0 {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, "dim".into()))
                .rect_filled(
                    sky,
                    0.0,
                    egui::Color32::from_black_alpha((170.0 * dim) as u8),
                );
        }
        self.custom_editor(ctx);
        self.disclosure_dialog(ctx);
        self.confirm_dialog(ctx);
        self.chrome.show(ctx);
        self.music_control(ctx);

        // the download's percentage, the game's exit and a settings.ini changed by the game
        self.update_notice(ctx);
        let mut wait = if self.job.is_some() { 100 } else { 1000 };
        if animating {
            wait = wait.min(haze::Haze::frame_time().as_millis() as u64);
        }
        // The logo's neon keeps orbiting when another window has the focus, at
        // half the pace. Nothing tells us whether the window can be seen.
        let (minimized, focused) = ctx.input(|i| (i.viewport().minimized == Some(true), i.focused));
        if self.page == Page::Play && !minimized && !self.game_running() {
            wait = wait.min(if focused { 16 } else { 33 });
        }
        if self.pad.holding() {
            wait = wait.min(30);
        }
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

const GAME_RUNNING: &str = "Locked: the game is running. Settings can be changed after it closes.";

/// What the game reads at start, so it must not change while the game runs.
fn locked(action: &Action) -> bool {
    use install::Row::{Build, Channel, GameExe, InstallDir, RuntimeDir, ViseSwitch};
    match action {
        Action::Setting(_)
        | Action::VodkaResolution
        | Action::Launch(_)
        | Action::Custom
        | Action::Var(_)
        | Action::IntroMovies
        | Action::GameMode
        | Action::CrashLog => true,
        Action::Install(row) => {
            matches!(row, RuntimeDir | Build | GameExe | Channel | InstallDir | ViseSwitch)
        }
        _ => false,
    }
}

/// Whether an input on `action` is thrown out.
fn blocks(game_running: bool, action: &Action) -> bool {
    game_running && locked(action)
}

/// The config values `locked` actions write.
fn guarded(name: &str) -> bool {
    name == "runtime" || name == "game_exe" || name.starts_with("runtimes.")
}

/// A locked row shows its value dimmed, with the reason.
fn locked_row(mut row: MenuRow) -> MenuRow {
    if !locked(&row.action) {
        return row;
    }
    let value = match &row.control {
        Control::Slider { text, .. } | Control::Pick(text) | Control::Info(text) => text.clone(),
        Control::Button { value, .. } => value.clone(),
        Control::Greyed { .. } | Control::Keys { .. } => return row,
    };
    row.control = Control::Greyed {
        value,
        action: "Locked".to_owned(),
        why: GAME_RUNNING.to_owned(),
    };
    row.warning = Some(GAME_RUNNING.to_owned());
    row
}

/// Appends `(name, old, new)` for every value that differs.
fn diff(
    path: &str,
    old: &serde_json::Value,
    new: &serde_json::Value,
    out: &mut Vec<(String, String, String)>,
) {
    use serde_json::Value::{Null, Object};
    if let (Object(a), Object(b)) = (old, new) {
        let keys: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).collect();
        for key in keys {
            let name = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            diff(&name, a.get(key).unwrap_or(&Null), b.get(key).unwrap_or(&Null), out);
        }
    } else if old != new {
        out.push((path.to_owned(), old.to_string(), new.to_string()));
    }
}

#[cfg(test)]
mod change_log_tests {
    use super::{Action, blocks, diff, guarded};

    #[test]
    fn a_running_game_blocks_settings_but_not_everything() {
        assert!(blocks(true, &Action::Setting("gamma".into())));
        assert!(blocks(true, &Action::Launch(0)));
        assert!(blocks(true, &Action::Install(super::install::Row::Channel)));
        assert!(!blocks(false, &Action::Launch(0)));
        assert!(!blocks(true, &Action::Install(super::install::Row::PlayLogo)));
        assert!(guarded("runtimes.larp.launch.LARP_REFLEX") && !guarded("play_logo"));
    }
    use serde_json::json;

    #[test]
    fn a_change_becomes_one_line_per_field() {
        let old = json!({"runtime": "larp", "runtimes": {"larp": {"gamemode": true, "dir": "a"}}});
        let new = json!({"runtime": "larp", "runtimes": {"larp": {"gamemode": false, "dir": "a", "extra": 1}}});
        let mut out = Vec::new();
        diff("", &old, &new, &mut out);
        let text: Vec<_> = out.iter().map(|(n, o, v)| format!("{n}: {o} -> {v}")).collect();
        assert_eq!(
            text,
            ["runtimes.larp.extra: null -> 1", "runtimes.larp.gamemode: true -> false"]
        );
    }
}
