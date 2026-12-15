//! Port Watch: PortWatch VI's ranking of GTA VI port builds and its news log,
//! and BuildWatch VI's own ranking, each read once an hour from its site so
//! the sites never have to be opened. The two score differently, so they are
//! kept as separate lists and their scores are never mixed.

use super::{Action, App, Done, MenuRow};
use crate::style::{Control, Event};
use launcher::{
    buildwatch, history,
    portwatch::{self, Build, Report, Story},
};

/// The lists of the Port Watch page, one tab each.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum WatchTab {
    PortBuilds,
    PortNews,
    BuildWatch,
}

impl WatchTab {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::PortBuilds => "PortWatch Builds",
            Self::PortNews => "PortWatch News",
            Self::BuildWatch => "BuildWatch Builds",
        }
    }
}

/// What each of PortWatch's status words says.
fn status_meaning(status: &str) -> &'static str {
    match status {
        "Lab Active" => "PortWatch's testers are trying this build now.",
        "Private" => "The build is not public. PortWatch only has what testers report.",
        "Retired" => "The project has stopped, or its build is gone.",
        "Offline" => "The build is no longer online.",
        "Tracked" => "PortWatch follows the project but has few or no test reports.",
        "Watchlist" => "A new project PortWatch is keeping an eye on. Nothing is proven yet.",
        _ => "PortWatch's own label for the build.",
    }
}

/// Which of the launcher's runtimes a build is, when `is` says it has the repository.
fn runtime(is: impl Fn(&str) -> bool) -> Option<&'static str> {
    [("skuza-oss/vodka", "Vodka"), ("larpcity/larp", "LARP")]
        .into_iter()
        .find(|(repo, _)| is(repo))
        .map(|(_, name)| name)
}

/// PortWatch names a build's repository at the end of its description.
fn supported(build: &Build) -> Option<&'static str> {
    runtime(|repo| build.about.ends_with(repo))
}

/// BuildWatch only has a link, which is a repository's page for some builds.
fn supported_link(link: &str) -> Option<&'static str> {
    let repo = link
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/')
        .trim_end_matches("/releases");
    runtime(|name| repo.eq_ignore_ascii_case(name))
}

fn age(fetched: u64, now: u64) -> String {
    match now.saturating_sub(fetched) / 60 {
        0 => "just now".to_owned(),
        m if m < 60 => format!("{m} minutes ago"),
        m if m < 48 * 60 => format!("{} hours ago", m / 60),
        m => format!("{} days ago", m / 1440),
    }
}

fn fps(build: &Build) -> String {
    fps_of((build.fps > 0.0).then_some(build.fps))
}

fn fps_of(fps: Option<f32>) -> String {
    fps.map_or_else(
        || "No FPS Reported".to_owned(),
        |fps| format!("{fps:.1} FPS"),
    )
}

impl App {
    /// Asks each tracker again when its saved copy is over an hour old.
    pub(super) fn fetch_watch(&mut self) {
        let now = history::now();
        let old = |fetched: Option<u64>, fresh: u64| {
            fetched.is_none_or(|fetched| now.saturating_sub(fetched) >= fresh)
        };
        if old(self.watch.as_ref().map(|r| r.fetched), portwatch::FRESH)
            && !std::mem::replace(&mut self.watching, true)
        {
            let state = self.paths.state.clone();
            self.background(move || {
                Done::Watch(portwatch::fetch(&state, now).map_err(|error| format!("{error:#}")))
            });
        }
        if old(
            self.build_watch.as_ref().map(|r| r.fetched),
            buildwatch::FRESH,
        ) && !std::mem::replace(&mut self.build_watching, true)
        {
            let state = self.paths.state.clone();
            self.background(move || {
                Done::BuildWatch(
                    buildwatch::fetch(&state, now).map_err(|error| format!("{error:#}")),
                )
            });
        }
    }

    pub(super) fn watched(&mut self, result: Result<Report, String>) {
        self.watching = false;
        match result {
            Ok(report) => {
                self.watch = Some(report);
                self.watch_error = None;
            }
            // the saved copy is better than none
            Err(error) => self.watch_error = Some(error),
        }
    }

    pub(super) fn build_watched(&mut self, result: Result<buildwatch::Report, String>) {
        self.build_watching = false;
        match result {
            Ok(report) => {
                self.build_watch = Some(report);
                self.build_watch_error = None;
            }
            Err(error) => self.build_watch_error = Some(error),
        }
    }

    /// The tabs that have something to show. A tracker that has nothing yet
    /// keeps one tab, which says why (still reading, or the error).
    pub(super) fn watch_tabs(&self) -> Vec<WatchTab> {
        let mut tabs = vec![WatchTab::PortBuilds];
        if self.watch.as_ref().is_some_and(|r| !r.stories.is_empty()) {
            tabs.push(WatchTab::PortNews);
        }
        tabs.push(WatchTab::BuildWatch);
        tabs
    }

    fn watch_tab(&self) -> WatchTab {
        let tabs = self.watch_tabs();
        tabs.get(self.tab).copied().unwrap_or(tabs[0])
    }

    /// What the page says while the tab has no rows.
    pub(super) fn watch_empty(&self) -> &str {
        let build = self.watch_tab() == WatchTab::BuildWatch;
        let (error, reading) = if build {
            (&self.build_watch_error, self.build_watching)
        } else {
            (&self.watch_error, self.watching)
        };
        match (error, reading, build) {
            (Some(error), ..) => error,
            (None, true, true) => "Reading buildwatch.online…",
            (None, true, false) => "Reading portwatch.online…",
            (None, false, true) => "Nothing was listed on buildwatch.online.",
            (None, false, false) => "Nothing was listed on portwatch.online.",
        }
    }

    pub(super) fn open_link(&mut self, link: &str, event: Event) {
        if matches!(event, Event::Activate)
            && !link.is_empty()
            && let Err(error) = launcher::host::open(link)
        {
            self.message = format!("Could not open the page: {error}");
        }
    }

    pub(super) fn watch_rows(&self) -> Vec<MenuRow> {
        let now = history::now();
        let tab = self.watch_tab();
        if tab == WatchTab::BuildWatch {
            let Some(report) = &self.build_watch else {
                return Vec::new();
            };
            let source = footnote(
                "BuildWatch VI",
                buildwatch::URL,
                report.fetched,
                now,
                self.build_watch_error.is_some(),
            );
            return report
                .builds
                .iter()
                .map(|build| bw_row(build, &source, report.builds.iter().any(|b| b.upcoming)))
                .collect();
        }
        let Some(report) = &self.watch else {
            return Vec::new();
        };
        let source = footnote(
            "PortWatch VI",
            portwatch::URL,
            report.fetched,
            now,
            self.watch_error.is_some(),
        );
        if tab == WatchTab::PortNews {
            report
                .stories
                .iter()
                .map(|story| story_row(story, &source))
                .collect()
        } else {
            report
                .builds
                .iter()
                .map(|build| build_row(build, &source))
                .collect()
        }
    }
}

/// Credits the tracker a list was read from, and says its numbers are its own.
fn footnote(name: &str, url: &str, fetched: u64, now: u64, failed: bool) -> String {
    format!(
        "From {name} ({url}), read {}{}. Its scores and counts are its own; Leek Launcher has no say in them. PortWatch and BuildWatch score builds differently, so compare builds within one list, never across the two.",
        age(fetched, now),
        if failed {
            ", and the last try to refresh it failed"
        } else {
            ""
        }
    )
}

fn row(action: Action, label: String, value: String, open: bool) -> MenuRow {
    let control = if open {
        Control::Button {
            value,
            action: "OPEN".to_owned(),
        }
    } else {
        Control::Info(value)
    };
    MenuRow {
        action,
        label,
        control,
        about: String::new(),
        warning: None,
        flag: false,
        footnote: String::new(),
        can_reset: false,
        group: None,
    }
}

fn build_row(build: &Build, source: &str) -> MenuRow {
    let link = build.link.clone().unwrap_or_default();
    let mut row = row(
        Action::Open(link.clone()),
        build.name.clone(),
        format!("{:.1}%, {}", build.score, fps(build)),
        !link.is_empty(),
    );
    let ours = supported(build).map_or_else(
        || "Not supported in Leek Launcher.".to_owned(),
        |name| format!("Supported in Leek Launcher: the {name} runtime."),
    );
    row.about = format!(
        "Progress: {:.1}% on PortWatch's scale of 0 to 100. 10 means the game's program runs, 50 means a character can be controlled, and 100 means complete, at least 30 FPS and stable.\n\nAverage FPS: {}. Testers: {}.\n\nStatus: {}. {}\n\nAbout: {}.\n\n{ours}{}",
        build.score,
        fps(build),
        build.testers,
        build.status,
        status_meaning(&build.status),
        build.about,
        if link.is_empty() {
            "\n\nThis build has no public page."
        } else {
            "\n\nOpen goes to the project's page in your browser."
        }
    );
    if matches!(build.status.as_str(), "Retired" | "Offline") {
        row.warning = Some("This build may no longer be available.".to_owned());
    }
    row.footnote = source.to_owned();
    row
}

/// What each of BuildWatch's status words says.
fn bw_status_meaning(status: &str) -> &'static str {
    match status {
        "Playable" => "BuildWatch lists the build as playable.",
        "In-Game" => {
            "BuildWatch's label for a build that gets into the game but is not yet rated playable."
        }
        "Private" => "The build is not public. BuildWatch only has what its developers sent it.",
        _ => "BuildWatch's own label for the build.",
    }
}

fn bw_row(build: &buildwatch::Build, source: &str, split: bool) -> MenuRow {
    let link = build.link.clone().unwrap_or_default();
    let checked = if build.verified {
        "Verified"
    } else {
        "Estimated"
    };
    let value = if build.upcoming {
        format!("{}%, Coming Soon", build.score)
    } else {
        // a build without a reported FPS says so in its explanation, not here
        let fps = build.fps.map(|fps| format!("{fps:.1} FPS, "));
        format!("{}%, {}{checked}", build.score, fps.unwrap_or_default())
    };
    let mut row = row(
        Action::Open(link.clone()),
        build.name.clone(),
        value,
        !link.is_empty(),
    );
    let ours = supported_link(&link).map_or_else(
        || "Not supported in Leek Launcher.".to_owned(),
        |name| format!("Supported in Leek Launcher: the {name} runtime."),
    );
    let mut about = format!(
        "Score: {}% on BuildWatch's scale of 0 to 100. It shows how playable the build is today, or how close it is to the console version. 100 would be GTA VI at a stable 30 FPS on PC with no bugs, matching the console. This is not PortWatch's score; the two sites measure differently.",
        build.score
    );
    if build.makers.iter().any(|(_, score)| *score != build.score) {
        let makers: Vec<_> = build
            .makers
            .iter()
            .map(|(name, score)| format!("{name} {score}%"))
            .collect();
        about += &format!("\n\nScore by graphics card maker: {}.", makers.join(", "));
    } else if !build.makers.is_empty() {
        let makers: Vec<_> = build.makers.iter().map(|(name, _)| name.as_str()).collect();
        about += &format!("\n\nListed for graphics cards from: {}.", makers.join(", "));
    }
    about += &format!(
        "\n\n{checked}: {}",
        if build.verified {
            "BuildWatch ran this build on its own test PC, so its score is what BuildWatch measured."
        } else {
            "BuildWatch has not tested this build itself yet. Its score is an estimate from public reports and developer information, and it does not move BuildWatch's main progress bar."
        }
    );
    about += &format!(
        "\n\nAverage FPS: {}, as BuildWatch lists it.",
        fps_of(build.fps)
    );
    let parts: Vec<_> = [
        ("Stability", "how steadily it runs", build.stability),
        (
            "Graphics",
            "how close its visuals are to the console",
            build.graphics,
        ),
        ("Story", "how much of the story can be played", build.story),
    ]
    .into_iter()
    .filter_map(|(name, what, value)| value.map(|v| format!("{name}: {v}% ({what})")))
    .collect();
    if !parts.is_empty() {
        about += &format!("\n\n{}. Each is out of 100.", parts.join(". "));
    }
    about += &format!(
        "\n\nStatus: {}. {}",
        build.status,
        bw_status_meaning(&build.status)
    );
    about += &format!("\n\nSystem: {}. {ours}", build.system);
    if !build.summary.is_empty() {
        about += &format!("\n\nBuildWatch says: {}", build.summary);
    }
    let by = (!build.author.is_empty()).then(|| format!("Made by {}. ", build.author));
    let changed = (!build.updated.is_empty())
        .then(|| format!("Last changed on BuildWatch: {}.", build.updated));
    about += &format!(
        "\n\n{}{}",
        by.unwrap_or_default(),
        changed.unwrap_or_default()
    );
    about += if link.is_empty() {
        "\n\nBuildWatch gives no page for this build."
    } else {
        "\n\nOpen goes to the page BuildWatch gives for this build, in your browser. It may be a repository, a download page or a chat server."
    };
    row.about = about;
    if build.upcoming {
        row.warning = Some(
            "BuildWatch lists this build as coming soon. It is not yet in BuildWatch's race."
                .to_owned(),
        );
    }
    if split {
        row.group = Some(if build.upcoming {
            "Upcoming, Not Ranked Yet".to_owned()
        } else {
            "Ranked By Score".to_owned()
        });
    }
    row.footnote = source.to_owned();
    row
}

fn story_row(story: &Story, source: &str) -> MenuRow {
    let first = story
        .sources
        .first()
        .map(|(_, link)| link.clone())
        .unwrap_or_default();
    let mut row = row(
        Action::Open(first.clone()),
        story.title.clone(),
        format!("{}, {}", story.date, story.tag),
        !first.is_empty(),
    );
    row.about = if story.sources.is_empty() {
        story.summary.clone()
    } else {
        let names: Vec<_> = story
            .sources
            .iter()
            .map(|(name, _)| name.as_str())
            .collect();
        format!(
            "{}\n\nSources: {}. Open goes to {} in your browser.",
            story.summary,
            names.join(", "),
            names[0]
        )
    };
    row.footnote = source.to_owned();
    row
}
