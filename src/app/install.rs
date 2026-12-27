//! Install: find or download LARP, point at the game, add VISE.

use super::neon::Neon;
use super::{Action, App, Done, Job, MenuRow, PickFor, confirm::Sure, short};
use crate::style::{self, Control, Event};
use anyhow::Context as _;
use launcher::config::PlayLogo;
use launcher::{
    net::Asset,
    runtime::{
        Runtime,
        larp::{self, vise},
        pick, vodka,
    },
    update,
};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicU64, atomic::Ordering},
};

#[derive(Clone, Copy)]
pub(super) enum Row {
    RuntimeDir,
    Build,
    GameExe,
    Channel,
    InstallDir,
    Download,
    Setup,
    Vise,
    ViseSwitch,
    /// The script at this place in the build's list.
    Script(usize),
    UpdateCheck,
    UpdateOnStart,
    PlayLogo,
    ShareReports,
    ShowReport,
}

/// What a greyed Download row says, as its tooltip and in the detail pane.
const ALREADY_CURRENT: &str = "Already On The Most Recent Version. Double-click to check again, for example if the install is damaged.";
/// The same for First-Time Setup.
const ALREADY_SET_UP: &str = "Already Set Up. Double-click to run it again.";

/// The releases lists, once asked for or read from the last run's cache.
#[derive(Default)]
pub(super) enum Install {
    #[default]
    NotAsked,
    Asking,
    Failed(String),
    Known {
        larp: Vec<Asset>,
        vise: Vec<Asset>,
        /// From the cache, with GitHub still to be asked.
        check: bool,
        /// GitHub has blocked the runtime's repository.
        blocked: bool,
    },
}

/// The runtime's releases, VISE's, and whether GitHub blocks the runtime's.
pub(super) type Lists = (Vec<Asset>, Vec<Asset>, bool);

fn cache_file(state: &Path, runtime: Runtime) -> PathBuf {
    state.join(format!("releases-{}.json", runtime.name().to_lowercase()))
}

impl Install {
    /// The lists of the last check, so Play shows them at once.
    pub(super) fn cached(state: &Path, runtime: Runtime) -> Self {
        std::fs::read(cache_file(state, runtime))
            .ok()
            .and_then(|json| serde_json::from_slice(&json).ok())
            .map_or(Self::NotAsked, |(larp, vise)| Self::Known {
                larp,
                vise,
                check: true,
                blocked: false,
            })
    }

    pub(super) fn fetched(&mut self, result: Result<Lists, String>) {
        *self = match result {
            Ok((larp, vise, blocked)) => Install::Known {
                larp,
                vise,
                check: false,
                blocked,
            },
            // offline or rate limited: the cached lists are better than none
            Err(_) if matches!(self, Install::Known { .. }) => return,
            Err(error) => Install::Failed(error),
        };
    }

    pub(super) fn larp(&self, prerelease: bool) -> Option<&Asset> {
        match self {
            Install::Known { larp, .. } => pick(larp, prerelease),
            _ => None,
        }
    }

    /// The newest release, pre-release or not, or why there is none to show.
    pub(super) fn newest(&self) -> Result<&Asset, String> {
        match self {
            Install::Known { larp, .. } => larp.first(),
            _ => None,
        }
        .ok_or_else(|| self.state())
    }

    pub(super) fn failed(&self) -> bool {
        matches!(self, Install::Failed(_))
    }

    pub(super) fn blocked(&self) -> bool {
        matches!(self, Install::Known { blocked: true, .. })
    }

    pub(super) fn vise(&self) -> Option<&Asset> {
        match self {
            Install::Known { vise, .. } => pick(vise, false),
            _ => None,
        }
    }

    fn state(&self) -> String {
        match self {
            Install::NotAsked | Install::Asking => "asking GitHub…".to_owned(),
            Install::Failed(_) => "GitHub did not answer".to_owned(),
            Install::Known { blocked: true, .. } => "Blocked On GitHub".to_owned(),
            Install::Known { .. } => "none found".to_owned(),
        }
    }
}

impl App {
    pub(super) fn fetch_releases(&mut self, again: bool) {
        match &mut self.install {
            Install::NotAsked => self.install = Install::Asking,
            Install::Failed(_) if again => self.install = Install::Asking,
            // what is shown stays until the answer is in
            Install::Known { check, .. } if *check => *check = false,
            Install::Known { blocked, .. } if *blocked && again => self.install = Install::Asking,
            _ => return,
        }
        let runtime = self.config.runtime;
        let cache = cache_file(&self.paths.state, runtime);
        self.background(move || {
            let own = runtime.releases();
            let blocked = own.as_ref().is_err_and(launcher::net::blocked);
            // VISE has its own repository, so a blocked runtime does not stop it
            let own = if blocked { Ok(Vec::new()) } else { own };
            let lists = own.and_then(|own| {
                let vise = match runtime {
                    Runtime::Larp => vise::releases()?,
                    Runtime::Vodka => Vec::new(),
                };
                Ok((own, vise))
            });
            // a cache: if it cannot be written, the next start just asks first
            if let Ok(lists) = &lists
                && let Ok(json) = serde_json::to_vec(lists)
            {
                let _ = cache.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(&cache, json);
            }
            Done::Releases(
                runtime,
                lists
                    .map(|(own, vise)| (own, vise, blocked))
                    .map_err(|e| format!("{e:#}")),
            )
        });
    }

    pub(super) fn install_root(&self) -> PathBuf {
        let runtime = self.config.runtime.name().to_lowercase();
        let chosen = self.config.entry().install_dir.clone();
        chosen.unwrap_or_else(|| self.paths.share.join(runtime))
    }

    /// Where VISE goes, so only LARP has one.
    fn larp_bin(&self) -> Option<PathBuf> {
        if self.config.runtime != Runtime::Larp {
            return None;
        }
        let dir = self.config.entry().dir.as_ref()?;
        self.config.runtime.is_dir(dir).then(|| dir.join("bin"))
    }

    pub(super) fn vise_state(&self) -> Option<vise::State> {
        Some(vise::state(&self.larp_bin()?))
    }

    /// What the VISE button would do; `Err` says why it is off.
    pub(super) fn vise_button(&self) -> Result<String, String> {
        let state = self.vise_state().ok_or("Choose or install LARP first.")?;
        if let Some(job) = &self.job {
            return Err(format!("{} {}", job.what, job.percent()));
        }
        if self.game_running() {
            return Err("Close the game first.".to_owned());
        }
        let latest = self.install.vise().ok_or_else(|| self.install.state())?;
        let version = latest.tag.trim_start_matches('v');
        Ok(match state {
            vise::State::Missing => format!("INSTALL {}", latest.tag),
            vise::State::Installed {
                version: Some(v), ..
            } if v == version => "REINSTALL".to_owned(),
            vise::State::Installed { .. } => format!("UPDATE TO {}", latest.tag),
        })
    }

    pub(super) fn install_vise(&mut self) {
        if self.vise_button().is_err() {
            return;
        }
        let (Some(bin), Some(asset)) = (self.larp_bin(), self.install.vise().cloned()) else {
            return;
        };
        let done = self.start_job("Installing VISE", asset.size);
        let work = self.paths.share.join("vise-download");
        self.background(move || {
            let mut progress = |n| done.store(n, Ordering::Relaxed);
            Done::Vise(
                vise::install(&asset, &bin, &work, &mut progress)
                    .map_err(|e| format!("VISE: {e:#}")),
            )
        });
    }

    fn start_job(&mut self, what: &'static str, total: u64) -> Arc<AtomicU64> {
        let done = Arc::new(AtomicU64::new(0));
        self.job = Some(Job {
            what,
            total,
            done: done.clone(),
        });
        done
    }

    /// Downloads the release picked by the channel. `replace`: the folder it
    /// goes to is replaced even if it already holds that release.
    fn download_larp(&mut self, replace: bool) {
        if self.job.is_some() || self.game_running() {
            return;
        }
        let Some(asset) = self.install.larp(self.config.entry().prerelease).cloned() else {
            return;
        };
        let root = self.install_root();
        let runtime = self.config.runtime;
        let from = self.config.entry().dir.clone();
        let log = self.paths.state.join("carry-over.log");
        let done = self.start_job("Downloading", asset.size);
        self.background(move || {
            let mut progress = |n| done.store(n, Ordering::Relaxed);
            let dest = root.join(&asset.tag);
            let aside = root.join(format!(".{}.replaced", asset.tag));
            let result = swap_in(&dest, &aside, replace, |aside| {
                let dir = runtime.install(&asset, &root, &mut progress)?;
                // where the folder in use is now
                let old = from.as_deref().map(|from| match from.strip_prefix(&dest) {
                    Ok(inside) if replace => aside.join(inside),
                    _ => from.to_owned(),
                });
                // the old folder stays in use when the saves did not come over
                if let Some(old) = &old
                    && runtime == Runtime::Larp
                {
                    larp::carry_over(old, &dir, &log).with_context(|| {
                        if replace {
                            "saves not copied, old folder put back".to_owned()
                        } else {
                            format!("saves not copied, old folder kept. New: {}", short(&dir))
                        }
                    })?;
                }
                Ok(dir)
            });
            Done::Installed(result.map_err(|e| format!("{}: {e:#}", runtime.name())))
        });
    }

    /// The Download row, done again over the same release, after Yes.
    pub(super) fn reinstall(&mut self) {
        // ask GitHub again too; the release shown is the one put back
        if let Install::Known { check, .. } = &mut self.install {
            *check = true;
        }
        self.fetch_releases(true);
        self.download_larp(true);
    }

    /// Whether the runtime in use is already the release the Download row fetches.
    fn download_current(&self) -> bool {
        let entry = self.config.entry();
        let usable = entry
            .dir
            .as_deref()
            .is_some_and(|d| self.config.runtime.is_dir(d));
        let release = self.install.larp(entry.prerelease).map(|a| a.tag.as_str());
        up_to_date(entry.dir.as_deref(), usable, &self.install_root(), release)
            || self.installed_is(release)
    }

    /// The version a Vodka folder holds, from its own changelog: a folder put
    /// there by hand is not under the launcher's install folder, so the
    /// folder's name says nothing about it.
    fn installed_version(&self) -> Option<String> {
        let dir = self.config.entry().dir.as_deref()?;
        (self.config.runtime == Runtime::Vodka && vodka::is_dir(dir))
            .then(|| vodka::version(dir))
            .flatten()
    }

    /// Whether the folder in use holds `release` or a newer one.
    fn installed_is(&self, release: Option<&str>) -> bool {
        let (Some(have), Some(release)) = (self.installed_version(), release) else {
            return false;
        };
        vodka::at_least(&have, release)
    }

    fn setup_ready(&self) -> bool {
        let vodka = self.config.runtime == Runtime::Vodka;
        setup_done(vodka, self.config.entry().dir.as_deref(), &self.data_home)
    }

    pub(super) fn install_rows(&self) -> Vec<MenuRow> {
        let row = |row, label: &str, control, about: &str| MenuRow {
            action: Action::Install(row),
            label: label.to_owned(),
            control,
            about: about.to_owned(),
            warning: None,
            flag: false,
            footnote: String::new(),
            can_reset: false,
            lock: None,
            group: None,
        };
        let button = |value: String, action: &str| Control::Button {
            value,
            action: action.to_owned(),
        };

        let vodka = self.config.runtime == Runtime::Vodka;
        let name = self.config.runtime.name();
        let holds = if vodka {
            "vodka.exe and linux/run.sh"
        } else if cfg!(windows) {
            "bin/larp.exe and bin/launch.ps1"
        } else {
            "bin/larp.exe and linux/run.sh"
        };
        let has_dir = self
            .config
            .entry()
            .dir
            .as_deref()
            .is_some_and(|d| self.config.runtime.is_dir(d));

        let mut larp = row(
            Row::RuntimeDir,
            &format!("{name} folder"),
            button(
                self.config
                    .entry()
                    .dir
                    .as_deref()
                    .map_or("Not Set".to_owned(), short),
                "CHOOSE",
            ),
            &if self.install.blocked() {
                format!("Choose the folder that holds {holds}.")
            } else {
                format!(
                    "Already have {name}? Choose the folder that holds {holds}. Otherwise download it below."
                )
            },
        );
        if self.config.entry().dir.is_some() && !has_dir {
            larp.flag = true;
            larp.warning = Some(format!("That folder no longer holds {holds}."));
        }

        let build = self.build_row(&row);

        let mut game = row(
            Row::GameExe,
            "Game",
            button(
                self.config
                    .game_exe
                    .as_deref()
                    .map_or("Not Set".to_owned(), short),
                "CHOOSE",
            ),
            "Your own copy of the game: choose game_scarlett_master.exe. The launcher downloads no game files and changes none.",
        );
        if self.config.game_exe.as_ref().is_some_and(|p| !p.is_file()) {
            game.flag = true;
            game.warning = Some("That file is not there any more.".to_owned());
        }

        let channel = if self.config.entry().prerelease {
            "Pre-release"
        } else {
            "Latest"
        };
        let release = self.install.larp(self.config.entry().prerelease);
        let version = release.map_or_else(|| self.install.state(), |a| a.tag.clone());
        let channel = row(
            Row::Channel,
            "Release channel",
            Control::Pick(format!("{channel} ({version})")),
            &format!(
                "Latest is {name}'s stable release. Pre-release is the newest test build: newer fixes, less tested."
            ),
        );

        let folder = row(
            Row::InstallDir,
            "Install to",
            button(short(&self.install_root()), "CHOOSE"),
            if cfg!(windows) {
                "Where downloads are unpacked. Each version gets its own folder, so an update never writes over the one you have. Your saves and settings are copied into the new one from the one in use."
            } else {
                "Where downloads are unpacked. Each version gets its own folder, so an update never writes over the one you have. Your saves and settings are kept elsewhere."
            },
        );

        let current = self.download_current();
        let download = match (&self.job, release) {
            (Some(job), _) => Control::Info(format!("{} {}", job.what, job.percent())),
            (None, Some(_)) if current => Control::Greyed {
                value: "Up To Date".to_owned(),
                action: "DOWNLOAD".to_owned(),
                why: ALREADY_CURRENT.to_owned(),
            },
            (None, Some(asset)) => {
                let size = format!("{} MB", asset.size / 1_000_000);
                match self.installed_version() {
                    Some(have) => button(
                        format!(
                            "{asset_tag} available, you have {have}, {size}",
                            asset_tag = asset.tag
                        ),
                        "UPDATE",
                    ),
                    None => button(size, "DOWNLOAD"),
                }
            }
            (None, None) => button(self.install.state(), "RETRY"),
        };
        let mut download = row(
            Row::Download,
            &format!("Download {name}"),
            download,
            &format!(
                "Fetches the {} package from github.com/{}, checks it against GitHub's SHA-256 and unpacks it.",
                if cfg!(windows) { "Windows" } else { "Linux" },
                if vodka { vodka::REPO } else { larp::REPO }
            ),
        );
        if let Install::Failed(error) = &self.install {
            download.flag = true;
            download.warning = Some(error.clone());
        } else if self.install.blocked() {
            download.flag = true;
            download.warning = Some(if vodka {
                format!(
                    "{}. {} {}",
                    vodka::DISCONTINUED,
                    vodka::DISCONTINUED_WHY,
                    vodka::DISCONTINUED_HERE
                )
            } else {
                super::play::blocked_on_github(name)
            });
        } else if current && self.job.is_none() {
            download.warning = Some(ALREADY_CURRENT.to_owned());
        }

        let ready = self.setup_ready();
        let mut setup = row(
            Row::Setup,
            "First-time setup",
            if ready {
                Control::Greyed {
                    value: "Already Set Up".to_owned(),
                    action: "RUN".to_owned(),
                    why: ALREADY_SET_UP.to_owned(),
                }
            } else {
                button("Needed".to_owned(), "RUN")
            },
            if vodka {
                "Runs Vodka's linux/setup.sh, which downloads Microsoft's shader compiler into the Vodka folder. Needed once per download. You also need Proton and umu-launcher installed."
            } else {
                "Runs LARP's linux/setup.sh: it makes the Proton prefix, installs Microsoft's d3dcompiler and links the DLSS files. Needed once on a new PC; safe to run again. You need Proton and umu-launcher installed."
            },
        );
        if ready {
            setup.warning = Some(ALREADY_SET_UP.to_owned());
        } else {
            setup.flag = true;
            setup.warning = Some(
                if vodka {
                    "No shader compiler yet. Run this before the first launch."
                } else {
                    "No Proton prefix yet. Run this before the first launch."
                }
                .to_owned(),
            );
        }

        let vise_control = match (self.vise_button(), self.vise_state()) {
            (Ok(action), state) => button(
                match state {
                    Some(vise::State::Installed { version, .. }) => {
                        version.map_or("installed".to_owned(), |v| format!("v{v} installed"))
                    }
                    _ => "Not Installed".to_owned(),
                },
                &action,
            ),
            (Err(why), _) => Control::Info(why),
        };
        let mut vise_row = row(
            Row::Vise,
            "VISE script extender",
            vise_control,
            "VISE loads Luau scripts and .asi plugins, with a trainer menu on F4. From github.com/letilav0/VISE (MIT), installed into LARP's bin folder. Your vise.ini, scripts and switched-off plugins are kept.",
        );
        vise_row.footnote = "Works with game build 1.0.2.1. Offline single-player only.".to_owned();

        let mut rows = vec![larp];
        rows.extend(build);
        rows.extend([game, channel, folder, download]);
        // LARP's Windows package needs no preparing
        if !cfg!(windows) {
            rows.push(setup);
        }
        if !vodka {
            rows.push(vise_row);
        }
        if let Some(vise::State::Installed { enabled, .. }) = self.vise_state() {
            rows.push(row(
                Row::ViseSwitch,
                "VISE",
                Control::Pick(if enabled { "Yes" } else { "No" }.to_owned()),
                "Switches VISE off without removing anything, by renaming its xinput1_4.dll.",
            ));
        }
        if let Some(bin) = self.larp_bin() {
            rows.extend(vise::scripts(&bin).into_iter().enumerate().map(|(n, script)| {
                let mut row = row(
                    Row::Script(n),
                    &format!("Script: {}", script.name),
                    Control::Pick(if script.enabled { "Yes" } else { "No" }.to_owned()),
                    if script.about.is_empty() { "A VISE Luau script." } else { &script.about },
                );
                row.footnote = format!(
                    "Switching renames {0}.luau and {0}.luau.off in the build's bin/scripts. VISE reads scripts when the game starts.",
                    script.name
                );
                row
            }));
        }
        // the launcher's own settings come last: not about the runtime
        let mut own = self.sharing_rows(&row);
        let logo = self.config.play_logo;
        let default = PlayLogo::DEFAULT;
        let mut logo_row = row(
            Row::PlayLogo,
            "Play Page Logo",
            Control::Pick(logo.name().to_owned()),
            "The logo above the Play button: Grand Theft Auto VI, or Claude Theft Auto, the launcher's own parody. Only the picture changes.",
        );
        logo_row.footnote = format!("Default: {}.", default.name());
        logo_row.can_reset = logo != default;
        own.push(logo_row);
        let mut check = row(
            Row::UpdateCheck,
            "Launcher Updates",
            button(format!("v{}", env!("CARGO_PKG_VERSION")), "CHECK NOW"),
            match update::way() {
                None => "Asks the launcher's own site for a newer version. This copy cannot update itself, so a notice links to the download page.",
                Some(way) if way.asks_password() => "Asks the launcher's own site for a newer version. An update is installed only when you press Install, and only if its signature checks out. Your system asks for your password first.",
                Some(_) => "Asks the launcher's own site for a newer version. An update is installed only when you press Install, and only if its signature checks out.",
            },
        );
        check.footnote = self.updates.status.clone();
        own.push(check);
        own.push(row(
            Row::UpdateOnStart,
            "Check On Start",
            Control::Pick(if self.config.update_check_off { "No" } else { "Yes" }.to_owned()),
            "Each start, the launcher's own site is asked whether a newer version is out; if one is, a small notice offers it.",
        ));
        rows.extend(own.into_iter().map(|mut row| {
            row.group = Some("Launcher Settings".to_owned());
            row
        }));
        rows
    }

    /// Which of the LARP folders found on this machine is in use; only when
    /// there is more than one to choose from.
    fn build_row(&self, row: &impl Fn(Row, &str, Control, &str) -> MenuRow) -> Option<MenuRow> {
        if self.builds.len() < 2 {
            return None;
        }
        let name = |dir: &Path| {
            dir.file_name()
                .map_or_else(|| short(dir), |n| n.to_string_lossy().into_owned())
        };
        let now = self.build_index();
        let text = match (now, self.config.entry().dir.as_deref()) {
            (Some(i), Some(dir)) => format!("{} ({} of {})", name(dir), i + 1, self.builds.len()),
            _ => format!("{} found", self.builds.len()),
        };
        let mut build = row(
            Row::Build,
            &format!("{} build", self.config.runtime.name()),
            Control::Pick(text),
            "Several folders of it were found on this machine, the newest first. Switching changes which one Play starts; your game settings and launch options are kept apart from the builds, and stay as they are.",
        );
        build.footnote = self
            .builds
            .iter()
            .map(|dir| {
                format!(
                    "{}{}",
                    if Some(dir.as_path()) == self.config.entry().dir.as_deref() {
                        "> "
                    } else {
                        "  "
                    },
                    short(dir)
                )
            })
            .collect::<Vec<_>>()
            .join("\n");
        Some(build)
    }

    fn build_index(&self) -> Option<usize> {
        let dir = self.config.entry().dir.as_deref()?;
        self.builds.iter().position(|b| b == dir)
    }

    pub(super) fn change_install(&mut self, row: Row, event: Event) {
        match (row, event) {
            (Row::Build, event) => {
                let len = self.builds.len() as i32;
                let now = self.build_index().map(|i| i as i32);
                let next = match (event, now) {
                    (Event::Set(i), _) => i as i32,
                    (Event::Step(by), Some(now)) => now + by,
                    (Event::Step(by), None) => {
                        if by < 0 {
                            len - 1
                        } else {
                            0
                        }
                    }
                    (Event::Activate, now) => now.map_or(0, |n| n + 1),
                    (Event::Reset, _) => return,
                };
                if let Some(dir) = self
                    .builds
                    .get(next.rem_euclid(len.max(1)) as usize)
                    .cloned()
                {
                    self.message = format!("Using {}", short(&dir));
                    self.config.entry_mut().dir = Some(dir);
                    self.save_config();
                }
            }
            (Row::Channel, _) => {
                let entry = self.config.entry_mut();
                entry.prerelease = !entry.prerelease;
                self.save_config();
            }
            (Row::PlayLogo, event) => {
                self.config.play_logo = match event {
                    Event::Reset => PlayLogo::DEFAULT,
                    _ => self.config.play_logo.other(),
                };
                self.save_config();
                self.game_logo = style::game_logo(&self.ctx, self.config.play_logo);
                self.neon = Neon::new(&self.ctx, style::game_logo_file(self.config.play_logo));
            }
            (Row::UpdateOnStart, _) => {
                self.config.update_check_off = !self.config.update_check_off;
                self.save_config();
            }
            (Row::ShareReports, event) => self.change_sharing(event),
            (Row::ShowReport, Event::Activate) => self.show_report(false, None),
            (Row::ViseSwitch, _) => {
                if let (Some(bin), Some(vise::State::Installed { enabled, .. })) =
                    (self.larp_bin(), self.vise_state())
                    && let Err(error) = vise::set_enabled(&bin, !enabled)
                {
                    self.message = format!("VISE: {error:#}");
                }
            }
            (Row::Script(n), _) => {
                if self.game_running() {
                    self.message = "Close the game first.".to_owned();
                } else if let Some(bin) = self.larp_bin()
                    && let Some(script) = vise::scripts(&bin).get(n)
                    && let Err(error) = vise::set_script(&bin, &script.name, !script.enabled)
                {
                    self.message = format!("Script: {error:#}");
                }
            }
            (_, Event::Step(_) | Event::Set(_)) => {}
            (_, Event::Reset) => {}
            (Row::RuntimeDir, Event::Activate) => self.pick(PickFor::RuntimeDir),
            (Row::GameExe, Event::Activate) => self.pick(PickFor::GameExe),
            (Row::InstallDir, Event::Activate) => self.pick(PickFor::InstallDir),
            // greyed: Activate here is a double-click or a second Enter
            (Row::Download, Event::Activate) if self.download_current() => {
                self.ask(Sure::Reinstall)
            }
            (Row::Setup, Event::Activate) if self.setup_ready() => self.ask(Sure::SetupAgain),
            (Row::Download, Event::Activate) => {
                self.fetch_releases(true);
                self.download_larp(false);
            }
            (Row::Setup, Event::Activate) => self.run_setup(),
            (Row::UpdateCheck, Event::Activate) => self.check_for_updates(),
            (Row::Vise, Event::Activate) => {
                self.fetch_releases(true);
                self.install_vise();
            }
        }
    }

    pub(super) fn picked(&mut self, what: PickFor, path: PathBuf) {
        match what {
            PickFor::RuntimeDir => match self.config.runtime.find_dir(&path) {
                Some(dir) => {
                    self.message = format!("Using {}", short(&dir));
                    self.config.entry_mut().dir = Some(dir);
                }
                None => {
                    let name = self.config.runtime.name();
                    self.message = format!("No {name} in {}", short(&path));
                }
            },
            PickFor::GameExe => self.config.game_exe = Some(path),
            PickFor::InstallDir => self.config.entry_mut().install_dir = Some(path),
            PickFor::Setting(key) => {
                let mut folder = path.display().to_string();
                // LARP runs under Wine: the folder as its Z: drive sees it
                if !cfg!(windows) {
                    folder = format!("Z:{}", folder.replace('/', "\\"));
                }
                self.write_setting(&key, &folder);
                return;
            }
        }
        self.save_config();
    }
}

/// Runs `install`, which puts a runtime in `dest`. With `replace`, what is in
/// `dest` is first moved to `aside`, deleted once `install` has worked, and put
/// back if it did not: a failed download never costs the folder in use.
fn swap_in(
    dest: &Path,
    aside: &Path,
    replace: bool,
    install: impl FnOnce(&Path) -> anyhow::Result<PathBuf>,
) -> anyhow::Result<PathBuf> {
    if !replace || !dest.exists() {
        return install(aside);
    }
    if aside.exists() {
        anyhow::bail!("{} is in the way; move it away first", aside.display());
    }
    std::fs::rename(dest, aside).context("moving the old folder aside")?;
    match install(aside) {
        Ok(dir) => {
            // a leftover only makes the next reinstall ask to move it away
            let _ = std::fs::remove_dir_all(aside);
            Ok(dir)
        }
        Err(error) => {
            let _ = std::fs::remove_dir_all(dest);
            std::fs::rename(aside, dest)
                .with_context(|| format!("{error:#}; the old folder is at {}", aside.display()))?;
            Err(error)
        }
    }
}

/// Whether the runtime in use is the release the Download row would fetch:
/// the folder this launcher unpacked for it, `root/<tag>`, or the one just
/// inside it. Anything not known for sure is "no", so the row stays usable.
fn up_to_date(in_use: Option<&Path>, usable: bool, root: &Path, release: Option<&str>) -> bool {
    let (Some(dir), Some(tag)) = (in_use, release) else {
        return false;
    };
    let same = |a: &Path, b: &Path| {
        a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
    };
    let at = root.join(tag);
    usable && (same(dir, &at) || dir.parent().is_some_and(|parent| same(parent, &at)))
}

/// Whether first-time setup has been done: Vodka's shader compiler is in its
/// folder, LARP's Proton prefix has been made.
fn setup_done(vodka: bool, dir: Option<&Path>, data_home: &Path) -> bool {
    if vodka {
        dir.is_some_and(vodka::has_compiler)
    } else {
        data_home.join("pfx/pfx/system.reg").exists()
    }
}

#[cfg(test)]
mod release_cache {
    use super::*;

    #[test]
    fn last_lists_show_at_once_and_outlast_a_failed_check() {
        let state = tempfile::tempdir().unwrap();
        let cached = || Install::cached(state.path(), Runtime::Larp);
        assert!(matches!(cached(), Install::NotAsked));

        let asset = r#"{"tag":"v1","prerelease":false,"name":"a.zip","url":"u",
            "size":1,"sha256":"s","notes":"n","published":"p","page":"g"}"#;
        std::fs::write(
            cache_file(state.path(), Runtime::Larp),
            format!("[[{asset}],[]]"),
        )
        .unwrap();
        let mut install = cached();
        assert!(matches!(install, Install::Known { check: true, .. }));
        install.fetched(Err("offline".to_owned()));
        assert_eq!(install.newest().unwrap().tag, "v1");

        // a blocked repository is an answer: nothing is offered from the cache
        let vise = install.newest().unwrap().clone();
        install.fetched(Ok((Vec::new(), vec![vise], true)));
        assert!(install.blocked() && install.vise().is_some());
        assert_eq!(install.newest().unwrap_err(), "Blocked On GitHub");
    }
}

#[cfg(test)]
mod greyed {
    use super::*;
    use std::fs;

    #[test]
    fn up_to_date_only_when_the_folder_in_use_is_the_release_shown() {
        let root = Path::new("/share/larp");
        let at = root.join("v1");
        let latest = Some("v1");
        assert!(up_to_date(Some(&at), true, root, latest));
        // the package unpacks to a folder just inside
        assert!(up_to_date(Some(&at.join("larp-linux")), true, root, latest));
        // an older release, another place, or a folder that was changed by hand
        assert!(!up_to_date(Some(&root.join("v0")), true, root, latest));
        assert!(!up_to_date(
            Some(Path::new("/home/me/larp")),
            true,
            root,
            latest
        ));
        assert!(!up_to_date(
            Some(&at.join("a").join("b")),
            true,
            root,
            latest
        ));
        // a name that only starts like the release
        assert!(!up_to_date(Some(&root.join("v10")), true, root, latest));
    }

    #[test]
    fn stays_usable_when_nothing_is_known() {
        let root = Path::new("/share/larp");
        let at = root.join("v1");
        // release list not loaded, or GitHub did not answer
        assert!(!up_to_date(Some(&at), true, root, None));
        // no folder chosen yet, or the folder no longer holds the runtime
        assert!(!up_to_date(None, false, root, Some("v1")));
        assert!(!up_to_date(Some(&at), false, root, Some("v1")));
    }

    #[test]
    fn a_link_to_the_release_folder_counts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("larp");
        fs::create_dir_all(root.join("v1")).unwrap();
        let link = tmp.path().join("link");
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("v1"), &link).unwrap();
        #[cfg(unix)]
        assert!(up_to_date(Some(&link), true, &root, Some("v1")));
    }

    #[test]
    fn setup_is_done_by_what_it_leaves_behind() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, data) = (tmp.path().join("vodka"), tmp.path().join("data"));
        fs::create_dir_all(&dir).unwrap();
        // nothing yet, and no folder at all
        assert!(!setup_done(true, Some(&dir), &data));
        assert!(!setup_done(true, None, &data));
        assert!(!setup_done(false, Some(&dir), &data));
        fs::write(dir.join("d3dcompiler_47.dll"), b"x").unwrap();
        assert!(setup_done(true, Some(&dir), &data));
        // the prefix is LARP's, and is not the Vodka folder
        assert!(!setup_done(false, Some(&dir), &data));
        fs::create_dir_all(data.join("pfx/pfx")).unwrap();
        fs::write(data.join("pfx/pfx/system.reg"), b"x").unwrap();
        assert!(setup_done(false, None, &data));
    }

    /// A folder with one file in it, standing for an install.
    fn folder(at: &Path, file: &str) {
        fs::create_dir_all(at).unwrap();
        fs::write(at.join(file), b"x").unwrap();
    }

    #[test]
    fn a_replaced_install_is_new_and_the_old_one_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, aside) = (tmp.path().join("v1"), tmp.path().join(".v1.replaced"));
        folder(&dest, "old");
        let dir = swap_in(&dest, &aside, true, |_| {
            // the old folder is out of the way while the new one is made
            assert!(!dest.exists() && aside.join("old").exists());
            folder(&dest, "new");
            Ok(dest.clone())
        })
        .unwrap();
        assert_eq!(dir, dest);
        assert!(dest.join("new").exists() && !dest.join("old").exists());
        assert!(!aside.exists());
    }

    #[test]
    fn a_failed_replacement_puts_the_old_folder_back() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, aside) = (tmp.path().join("v1"), tmp.path().join(".v1.replaced"));
        folder(&dest, "old");
        // failed halfway: the new folder is there, but the saves did not come over
        let result = swap_in(&dest, &aside, true, |_| {
            folder(&dest, "new");
            anyhow::bail!("offline")
        });
        assert!(result.unwrap_err().to_string().contains("offline"));
        assert!(dest.join("old").exists() && !dest.join("new").exists());
        assert!(!aside.exists());
    }

    #[test]
    fn a_replacement_never_overwrites_a_leftover() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, aside) = (tmp.path().join("v1"), tmp.path().join(".v1.replaced"));
        folder(&dest, "old");
        folder(&aside, "left");
        assert!(swap_in(&dest, &aside, true, |_| panic!("must not run")).is_err());
        assert!(dest.join("old").exists() && aside.join("left").exists());
    }

    #[test]
    fn without_replace_the_folder_is_left_to_the_install() {
        let tmp = tempfile::tempdir().unwrap();
        let (dest, aside) = (tmp.path().join("v1"), tmp.path().join(".v1.replaced"));
        folder(&dest, "old");
        swap_in(&dest, &aside, false, |_| {
            assert!(dest.join("old").exists());
            Ok(dest.clone())
        })
        .unwrap();
        // and with nothing there, replacing is just installing
        let fresh = tmp.path().join("v2");
        swap_in(&fresh, &tmp.path().join(".v2.replaced"), true, |_| {
            folder(&fresh, "new");
            Ok(fresh.clone())
        })
        .unwrap();
        assert!(fresh.join("new").exists());
    }
}
