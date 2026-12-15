//! Port Watch: PortWatch VI's ranking of GTA VI port builds and its news log,
//! read once an hour from portwatch.online so the site never has to be opened.

use super::{Action, App, Done, MenuRow};
use crate::style::{Control, Event};
use launcher::{
    history,
    portwatch::{self, Build, Report, Story},
};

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

/// Which of the launcher's runtimes a build is, by its repository.
fn supported(build: &Build) -> Option<&'static str> {
    [("skuza-oss/vodka", "Vodka"), ("larpcity/larp", "LARP")]
        .into_iter()
        .find(|(repo, _)| build.about.ends_with(repo))
        .map(|(_, name)| name)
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
    if build.fps > 0.0 {
        format!("{:.1} FPS", build.fps)
    } else {
        "No FPS Reported".to_owned()
    }
}

impl App {
    /// Asks PortWatch again when the saved copy is over an hour old.
    pub(super) fn fetch_watch(&mut self) {
        let now = history::now();
        let fresh = self
            .watch
            .as_ref()
            .is_some_and(|r| now.saturating_sub(r.fetched) < portwatch::FRESH);
        if fresh || std::mem::replace(&mut self.watching, true) {
            return;
        }
        let state = self.paths.state.clone();
        self.background(move || {
            Done::Watch(portwatch::fetch(&state, now).map_err(|error| format!("{error:#}")))
        });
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

    /// What the page says while it has no rows.
    pub(super) fn watch_empty(&self) -> &str {
        match (&self.watch_error, self.watching) {
            (Some(error), _) => error,
            (None, true) => "Reading portwatch.online…",
            (None, false) => "Nothing was listed on portwatch.online.",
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
        let Some(report) = &self.watch else {
            return Vec::new();
        };
        let now = history::now();
        let source = format!(
            "From PortWatch VI ({}), read {}{}. Its scores and counts are its own; Leek Launcher has no say in them.",
            portwatch::URL,
            age(report.fetched, now),
            if self.watch_error.is_some() {
                ", and the last try to refresh it failed"
            } else {
                ""
            }
        );
        if self.tab == 1 {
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
