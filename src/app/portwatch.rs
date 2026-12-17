//! Scoreboard: PortWatch VI's ranking of GTA VI port builds and its news log,
//! and BuildWatch VI's own ranking, each read once an hour from its site so
//! the sites never have to be opened. The two score differently, so they are
//! kept as separate lists and their scores are never mixed. The first tab joins
//! every site's numbers by name, and the second holds what players of this
//! launcher shared, each credited and each kept apart.

use std::collections::HashMap;

use super::{
    Action, App, Done, MenuRow,
    sorting::{Context, Sortable},
};
use crate::style::{Control, Event};
use launcher::{
    buildwatch, history,
    portwatch::{self, Build, Report, Story},
    report::{self, Community, Group, Outside},
};

/// The lists of the Scoreboard page, one tab each.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum WatchTab {
    Combined,
    Players,
    PortBuilds,
    PortNews,
    BuildWatch,
}

impl WatchTab {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Combined => "All Sources Combined",
            Self::Players => "Leek Launcher",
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
        1 => "1 minute ago".to_owned(),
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
        self.fetch_community();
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

    /// Asks the collector for the results when the saved copy is over an hour old.
    pub(super) fn fetch_community(&mut self) {
        let now = history::now();
        let fresh = self
            .community
            .as_ref()
            .is_some_and(|c| now.saturating_sub(c.fetched) < report::FRESH);
        if !fresh && !std::mem::replace(&mut self.community_reading, true) {
            let state = self.paths.state.clone();
            self.background(move || {
                Done::Community(report::fetch(&state, now).map_err(|error| format!("{error:#}")))
            });
        }
    }

    pub(super) fn community_read(&mut self, result: Result<Community, String>) {
        self.community_reading = false;
        match result {
            Ok(community) => {
                self.community = Some(community);
                self.community_error = None;
            }
            Err(error) => self.community_error = Some(error),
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
        let mut tabs = vec![WatchTab::Combined, WatchTab::Players, WatchTab::PortBuilds];
        if self.watch.as_ref().is_some_and(|r| !r.stories.is_empty()) {
            tabs.push(WatchTab::PortNews);
        }
        tabs.push(WatchTab::BuildWatch);
        tabs
    }

    /// What the tab on show can be sorted by.
    pub(super) fn watch_context(&self) -> Context {
        match self.watch_tab() {
            WatchTab::Combined => Context::Combined,
            WatchTab::Players => Context::Players,
            WatchTab::PortBuilds => Context::PortBuilds,
            WatchTab::PortNews => Context::PortNews,
            WatchTab::BuildWatch => Context::BuildWatch,
        }
    }

    fn watch_tab(&self) -> WatchTab {
        let tabs = self.watch_tabs();
        tabs.get(self.tab).copied().unwrap_or(tabs[0])
    }

    /// What the page says while the tab has no rows.
    pub(super) fn watch_empty(&self) -> &str {
        if matches!(self.watch_tab(), WatchTab::Combined | WatchTab::Players) {
            return match (&self.community_error, self.community_reading) {
                (Some(error), _) => error,
                (None, true) => "Reading the shared results…",
                (None, false) => "No shared results could be read.",
            };
        }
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
        let context = self.watch_context();
        let arrange = |items| self.view.arrange(context, items);
        if tab == WatchTab::Combined {
            return arrange(self.combined_tab(now));
        }
        if tab == WatchTab::Players {
            return arrange(self.community_rows(now));
        }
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
            return arrange(
                report
                    .builds
                    .iter()
                    .map(|build| {
                        let link = build.link.as_deref().unwrap_or_default();
                        let figures = Sortable {
                            name: build.name.clone(),
                            tags: format!("{} {}", build.status, build.author),
                            nums: vec![
                                Some(f64::from(build.score)),
                                build.fps.map(f64::from),
                                build.stability.map(f64::from),
                            ],
                            supported: supported_link(link).is_some(),
                        };
                        (figures, bw_row(build, &source, report.builds.iter().any(|b| b.upcoming)))
                    })
                    .collect(),
            );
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
            arrange(
                report
                    .stories
                    .iter()
                    .map(|story| {
                        let figures = Sortable {
                            name: story.title.clone(),
                            tags: format!("{} {}", story.tag, story.summary),
                            // 2026-12-11 as a number that grows with the date
                            nums: vec![story.date.replace('-', "").parse().ok()],
                            supported: false,
                        };
                        (figures, story_row(story, &source))
                    })
                    .collect(),
            )
        } else {
            arrange(
                report
                    .builds
                    .iter()
                    .map(|build| {
                        let figures = Sortable {
                            name: build.name.clone(),
                            tags: build.status.clone(),
                            nums: vec![
                                Some(f64::from(build.score)),
                                (build.fps > 0.0).then_some(f64::from(build.fps)),
                                Some(f64::from(build.testers)),
                            ],
                            supported: supported(build).is_some(),
                        };
                        (figures, build_row(build, &source))
                    })
                    .collect(),
            )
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
        lock: None,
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
    row.lock = private_badge(build.status == "Private", "PortWatch");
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
    row.lock = private_badge(build.status == "Private", "BuildWatch");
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

/// The PRIV badge and its tooltip, for a build a site lists as not public.
fn private_badge(private: bool, site: &str) -> Option<String> {
    private.then(|| {
        format!("PRIV: this build is not public, as {site} lists it. Its status and details are in the panel on the right.")
    })
}

/// A runner in the combined view: its numbers from each site, joined on its name.
struct Combined {
    name: String,
    score: Option<f32>,
    fps: Option<f32>,
    rating: Option<f32>,
    crashes: Option<u32>,
    seen: Vec<&'static str>,
}

/// The name a runner is joined on, as the site does it: no brackets, no version
/// numbers, lower case, letters and digits only.
fn runner_key(name: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    plain
        .split_whitespace()
        .filter(|word| !is_version(word))
        .collect::<String>()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// "0.7.2" or "v1.2": a version number, which is dropped from a runner's name.
fn is_version(word: &str) -> bool {
    let word = word.strip_prefix(['v', 'V']).unwrap_or(word);
    let parts: Vec<&str> = word.split('.').collect();
    parts.len() >= 2
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// One runner from one site: its best score, then its most runs, as the site keeps it.
fn best<'a>(rows: impl Iterator<Item = &'a Outside>) -> HashMap<String, &'a Outside> {
    let mut map: HashMap<String, &'a Outside> = HashMap::new();
    for row in rows {
        let key = runner_key(&row.name);
        let beats = map.get(&key).is_none_or(|old| {
            let (score, old_score) = (row.score.unwrap_or(0.0), old.score.unwrap_or(0.0));
            score > old_score
                || (score == old_score && row.runs.unwrap_or(0) > old.runs.unwrap_or(0))
        });
        if beats {
            map.insert(key, row);
        }
    }
    map
}

/// The average of the numbers there are; None when no site has one.
fn mean(values: &[Option<f32>]) -> Option<f32> {
    let known: Vec<f32> = values.iter().flatten().copied().collect();
    (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32)
}

/// Every runner the sites and our players know, joined by name, best score first.
fn combined_rows(community: &Community) -> Vec<Combined> {
    let from = |site: &str| best(community.outside.iter().filter(|o| o.source == site));
    let (vice, bw, pw) = (from("viceboard"), from("buildwatch"), from("portwatch"));
    // our own runs per runtime, weighted by runs, so they join the same way
    let mut own: HashMap<&str, (u32, f32)> = HashMap::new();
    for group in &community.results {
        if let Some(fps) = group.fps_median {
            let key = if group.runtime == "vodka" { "vodka" } else { "larpcity" };
            let total = own.entry(key).or_default();
            total.0 += group.runs;
            total.1 += fps * group.runs as f32;
        }
    }
    let mut keys: Vec<String> = vice
        .keys()
        .chain(bw.keys())
        .chain(pw.keys())
        .cloned()
        .collect();
    keys.extend(own.keys().map(|k| k.to_string()));
    keys.sort();
    keys.dedup();
    let mut rows: Vec<Combined> = keys
        .into_iter()
        .map(|key| {
            let (v, b, p) = (
                vice.get(&key).copied(),
                bw.get(&key).copied(),
                pw.get(&key).copied(),
            );
            let ours = own
                .get(key.as_str())
                .filter(|t| t.0 > 0)
                .map(|t| t.1 / t.0 as f32);
            let name = [v, p, b].into_iter().flatten().next().map_or_else(
                || if key == "vodka" { "Vodka" } else { "Larpcity" }.to_owned(),
                |r| r.name.split('(').next().unwrap_or_default().trim().to_owned(),
            );
            let fps_of = |f: Option<f32>| f.filter(|f| *f > 0.0);
            let mut seen = Vec::new();
            if v.is_some() {
                seen.push("ViceBoard");
            }
            if b.is_some() {
                seen.push("BuildWatch VI");
            }
            if p.is_some() {
                seen.push("PortWatch VI");
            }
            if ours.is_some() {
                seen.push("Leek Launcher");
            }
            Combined {
                name,
                score: mean(&[b.and_then(|r| r.score), p.and_then(|r| r.score)]),
                fps: mean(&[
                    v.and_then(|r| fps_of(r.fps)),
                    b.and_then(|r| fps_of(r.fps)),
                    p.and_then(|r| fps_of(r.fps)),
                    ours,
                ]),
                rating: v.and_then(|r| r.rating),
                crashes: v.and_then(|r| r.crashes),
                seen,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        let (x, y) = (
            a.score.unwrap_or(f32::NEG_INFINITY),
            b.score.unwrap_or(f32::NEG_INFINITY),
        );
        y.total_cmp(&x)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    rows
}

fn combined_row(entry: &Combined, read: &str) -> MenuRow {
    let value: Vec<String> = [
        entry.score.map(|s| format!("{s:.1}%")),
        entry.fps.map(|f| format!("{f:.1} FPS")),
        entry.rating.map(|r| format!("{r:.1} Of 5")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let mut out = row(
        Action::Open(String::new()),
        entry.name.clone(),
        if value.is_empty() {
            "Nothing Listed".to_owned()
        } else {
            value.join(", ")
        },
        false,
    );
    out.about = format!(
        "Score: the average of BuildWatch VI's and PortWatch VI's scores. Each site scores on its own scale, so this is a rough guide.\n\nFPS: the average of every site that reports one, and of Leek Launcher players' runs.\n\nRating: ViceBoard's average review, from 1 to 5. 5 is best.\n\nCrash reviews: {} of ViceBoard's reviews mention a crash.\n\nSeen On: {}.",
        entry
            .crashes
            .map_or("an unknown number".to_owned(), |n| n.to_string()),
        if entry.seen.is_empty() {
            "no site".to_owned()
        } else {
            entry.seen.join(", ")
        }
    );
    out.footnote = format!(
        "Combined from ViceBoard, BuildWatch VI, PortWatch VI and Leek Launcher players, read {read}. Each site scores in its own way, so treat this as a rough guide."
    );
    out
}

impl App {
    /// The first tab: every site's numbers and our players' results, joined by name.
    fn combined_tab(&self, now: u64) -> Vec<(Sortable, MenuRow)> {
        let Some(community) = &self.community else {
            return Vec::new();
        };
        let read = age(community.fetched, now);
        combined_rows(community)
            .iter()
            .map(|entry| {
                let figures = Sortable {
                    name: entry.name.clone(),
                    tags: entry.seen.join(" "),
                    nums: vec![
                        entry.score.map(f64::from),
                        entry.fps.map(f64::from),
                        entry.rating.map(f64::from),
                    ],
                    supported: false,
                };
                (figures, combined_row(entry, &read))
            })
            .collect()
    }
}

fn count(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl App {
    /// Leek Launcher's own results first, then each other site's, apart.
    fn community_rows(&self, now: u64) -> Vec<(Sortable, MenuRow)> {
        let Some(community) = &self.community else {
            return Vec::new();
        };
        let read = age(community.fetched, now);
        let failed = if self.community_error.is_some() {
            ", and the last try to refresh it failed"
        } else {
            ""
        };
        let ours = format!(
            "From the Leek Launcher collector ({}), read {read}{failed}. These are runs that players chose to share, grouped by runtime and graphics card family, and listed once at least {} runs agree. They are not tests by the launcher's makers.",
            report::URL.trim_end_matches("/v1/"),
            community.min_runs
        );
        let mut rows = Vec::new();
        if community.results.is_empty() {
            let mut row = row(
                Action::Open(String::new()),
                "Not Enough Reports Yet".to_owned(),
                format!("{} Needed", count(community.min_runs, "Run", "Runs")),
                false,
            );
            row.about = format!(
                "Not enough reports yet: a group appears once {} runs agree. A group is one runtime (LARP or Vodka) on one graphics card family, such as RTX 4070.\n\nReports come from players who chose Yes under Share Anonymous Run Reports on the Install page. No one is shown alone, so a group stays hidden until enough runs are in.",
                community.min_runs
            );
            row.footnote = ours.clone();
            row.group = Some("Leek Launcher Players".to_owned());
            let figures = Sortable {
                name: row.label.clone(),
                tags: String::new(),
                nums: Vec::new(),
                supported: false,
            };
            rows.push((figures, row));
        }
        rows.extend(community.results.iter().map(|group| {
            let runtime = if group.runtime == "vodka" { "Vodka" } else { "LARP" };
            let figures = Sortable {
                name: format!("{runtime} On {}", group.gpu),
                tags: String::new(),
                nums: vec![
                    group.fps_median.map(f64::from),
                    Some(f64::from(group.runs)),
                    Some(f64::from(group.crash_rate)),
                ],
                supported: true,
            };
            (figures, group_row(group, &ours, community.min_runs))
        }));
        rows
    }
}

fn group_row(group: &Group, source: &str, min_runs: u32) -> MenuRow {
    let runtime = if group.runtime == "vodka" { "Vodka" } else { "LARP" };
    let fps = |fps: Option<f32>| fps.map_or("No FPS Reported".to_owned(), |f| format!("{f:.1} FPS"));
    let mut row = row(
        Action::Open(String::new()),
        format!("{runtime} On {}", group.gpu),
        format!(
            "{}, {:.0}% Crashes, {}",
            fps(group.fps_median),
            group.crash_rate * 100.0,
            count(group.runs, "Run", "Runs")
        ),
        false,
    );
    row.about = format!(
        "{runtime} on {} cards: {} shared by players of Leek Launcher.\n\nRuns: how many shared runs are in this group. A group is listed once it has at least {min_runs}.\n\nMedian FPS: {}. Half of the runs averaged more than this, half less. Menus and loading screens are not counted.\n\nSlowest 1% FPS: {}. The median of the frame rate of each run's slowest 1 in 100 frames. Far below the median FPS means stutter.\n\nCrashes: {:.0}% of the runs crashed or did not start. The rest ended cleanly or were stopped.\n\nThe graphics card family is the model number without the variant: RTX 4070 covers a 4070 and a laptop 4070.",
        group.gpu,
        count(group.runs, "run", "runs"),
        fps(group.fps_median),
        fps(group.fps_low_median),
        group.crash_rate * 100.0
    );
    row.footnote = source.to_owned();
    row.group = Some("Leek Launcher Players".to_owned());
    row
}

