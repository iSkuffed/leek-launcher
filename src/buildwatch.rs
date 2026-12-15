//! BuildWatch VI's ranking of GTA VI port builds, read from the data file its
//! page at buildwatch.online draws the list from (the page itself is empty until
//! its script runs). One request, kept on disk, asked again at most once an hour.

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;
use std::{collections::HashMap, path::Path};

pub const URL: &str = "https://buildwatch.online/";
const DATA: &str = "https://buildwatch.online/builds.js";
const CACHE: &str = "buildwatch.json";
/// How long a saved copy is good for, in seconds.
pub const FRESH: u64 = 3600;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Build {
    pub name: String,
    pub author: String,
    /// Where the build is downloaded or followed; only https is kept.
    pub link: Option<String>,
    /// 0 to 100, BuildWatch's score for the build.
    pub score: f32,
    /// The score for each GPU maker, when BuildWatch lists the build for any.
    pub makers: Vec<(String, f32)>,
    /// "Playable", "In-Game" or "Private".
    pub status: String,
    /// True when BuildWatch ran the build itself, false when it only estimates.
    pub verified: bool,
    /// Announced but not yet in BuildWatch's race.
    pub upcoming: bool,
    pub system: String,
    pub stability: Option<f32>,
    pub graphics: Option<f32>,
    pub story: Option<f32>,
    pub fps: Option<f32>,
    /// BuildWatch's one-line summary.
    pub summary: String,
    /// When BuildWatch last changed the build, as a date.
    pub updated: String,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Report {
    /// When it was read, in seconds since 1970.
    pub fetched: u64,
    pub builds: Vec<Build>,
}

pub fn load(state: &Path) -> Option<Report> {
    serde_json::from_slice(&std::fs::read(state.join(CACHE)).ok()?).ok()
}

pub fn fetch(state: &Path, now: u64) -> Result<Report> {
    let js = crate::net::agent()
        .get(DATA)
        .call()
        .context("asking buildwatch.online")?
        .into_body()
        .read_to_string()?;
    let report = parse(&js, now)?;
    // a copy that cannot be kept only costs the next start a request
    let _ = std::fs::write(state.join(CACHE), serde_json::to_vec(&report)?);
    Ok(report)
}

#[derive(Deserialize)]
struct File {
    projects: Vec<serde_json::Value>,
}

/// BuildWatch writes a build's GPU makers as one word or as a list.
#[derive(Deserialize)]
#[serde(untagged)]
enum Makers {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize)]
struct Project {
    name: String,
    score: f32,
    #[serde(default)]
    author: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    vendor: Option<Makers>,
    #[serde(default, rename = "vendorScores")]
    vendor_scores: HashMap<String, f32>,
    #[serde(default)]
    verified: bool,
    #[serde(default, rename = "comingSoon")]
    coming_soon: bool,
    #[serde(default)]
    os: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    updated: String,
    #[serde(default)]
    desc: String,
    #[serde(default)]
    metrics: HashMap<String, String>,
}

/// `js` is `window.BUILDWATCH_DATA = { … };` with comments before it.
pub fn parse(js: &str, now: u64) -> Result<Report> {
    let data = js
        .find("BUILDWATCH_DATA")
        .and_then(|at| Some(&js[at + js[at..].find('{')?..]))
        .and_then(|json| {
            // reads the one object and leaves the `;` after it alone
            serde_json::Deserializer::from_str(json)
                .into_iter::<File>()
                .next()?
                .ok()
        });
    let mut builds: Vec<Build> = data
        .into_iter()
        .flat_map(|file| file.projects)
        .filter_map(|value| serde_json::from_value::<Project>(value).ok())
        .filter_map(build)
        .collect();
    // a redesigned site must show as an error, not as an empty list; the site
    // lists the race by score, with the announced builds after it
    if builds.is_empty() {
        bail!("buildwatch.online has changed its layout, so its list could not be read");
    }
    builds.sort_by(|a, b| {
        (a.upcoming, -a.score)
            .partial_cmp(&(b.upcoming, -b.score))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(Report {
        fetched: now,
        builds,
    })
}

fn percent(metrics: &HashMap<String, String>, key: &str) -> Option<f32> {
    let value = metrics.get(key)?.trim().trim_end_matches('%');
    value
        .parse()
        .ok()
        .filter(|v: &f32| (0.0..=100.0).contains(v))
}

fn build(p: Project) -> Option<Build> {
    if p.name.trim().is_empty() || !(0.0..=100.0).contains(&p.score) {
        return None;
    }
    let makers = match p.vendor {
        Some(Makers::One(one)) => vec![one],
        Some(Makers::Many(many)) => many,
        None => Vec::new(),
    }
    .into_iter()
    .map(|maker| {
        let score = p.vendor_scores.get(&maker).copied().unwrap_or(p.score);
        let name = match maker.as_str() {
            "nvidia" => "NVIDIA".to_owned(),
            "amd" => "AMD".to_owned(),
            "intel" => "Intel".to_owned(),
            other => other.to_owned(),
        };
        (name, score)
    })
    .collect();
    Some(Build {
        name: p.name,
        author: p.author,
        link: p.url.filter(|url| url.starts_with("https://")),
        score: p.score,
        makers,
        status: p.status,
        verified: p.verified,
        upcoming: p.coming_soon,
        system: match p.os.as_deref() {
            Some("linux") => "Linux",
            _ => "Windows",
        }
        .to_owned(),
        stability: percent(&p.metrics, "stability"),
        graphics: percent(&p.metrics, "graphics"),
        story: percent(&p.metrics, "story"),
        fps: p
            .metrics
            .get("fps")
            .and_then(|fps| fps.trim().parse().ok())
            .filter(|fps: &f32| *fps > 0.0),
        summary: p.desc,
        updated: p.updated.chars().take(10).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = r##"// Build data for BuildWatch VI. Generated by tools/update-builds.js.
window.BUILDWATCH_DATA = {
  "updated": "2026-12-14T16:17:14Z",
  "lowEndRanking": [],
  "projects": [
    {"name": "kelvaroq (private)", "author": "Kelvaroq Team", "score": 96, "status": "Private", "comingSoon": true,
     "vendor": ["nvidia", "amd"], "vendorScores": {"amd": 94}, "os": "windows", "verified": false,
     "url": "https://kelvaroq.eu/", "updated": "2026-12-12T01:25:00Z", "desc": "Coming soon.",
     "metrics": {"story": "100%", "stability": "93%", "graphics": "97%", "fps": "27.3"}},
    {"name": "vodka 0.7.2", "author": "skuza", "score": 94, "status": "Playable", "vendor": "nvidia",
     "os": "windows", "verified": true, "url": "https://github.com/skuza-oss/vodka", "updated": "2026-12-14T16:17:14Z",
     "desc": "Top build.", "images": [{"src": "https://x/y.png"}],
     "metrics": {"story": "N/A", "stability": "94%", "graphics": "90%", "fps": "29.4"}},
    {"name": "VIctory Bogdy", "score": 60, "status": "In-Game", "vendor": "amd", "os": "linux",
     "url": "http://insecure.example/", "metrics": {"fps": "N/A", "stability": "50%"}},
    {"name": "Heavy", "score": 99.5, "status": "Playable", "vendor": ["nvidia", "amd"], "vendorScores": {"amd": 90}, "verified": true},
    {"score": 50, "status": "Playable"},
    {"name": "Broken", "score": 400}
  ]
};
"##;

    #[test]
    fn reads_the_race_and_the_announced_builds() {
        let report = parse(DATA, 7).unwrap();
        let names: Vec<_> = report.builds.iter().map(|b| b.name.as_str()).collect();
        // by score, announced builds last; entries without a name or a sane score are dropped
        assert_eq!(
            names,
            [
                "Heavy",
                "vodka 0.7.2",
                "VIctory Bogdy",
                "kelvaroq (private)"
            ]
        );
        let vodka = &report.builds[1];
        assert_eq!(
            (vodka.score, vodka.fps, vodka.stability, vodka.story),
            (94.0, Some(29.4), Some(94.0), None)
        );
        assert_eq!(vodka.makers, [("NVIDIA".to_owned(), 94.0)]);
        assert_eq!(vodka.updated, "2026-12-14");
        assert!(vodka.verified && !vodka.upcoming);
        assert_eq!(
            vodka.link.as_deref(),
            Some("https://github.com/skuza-oss/vodka")
        );
        // each GPU maker has its own score when the site gives one
        assert_eq!(
            report.builds[0].makers,
            [("NVIDIA".to_owned(), 99.5), ("AMD".to_owned(), 90.0)]
        );
        let bogdy = &report.builds[2];
        assert_eq!((bogdy.link.clone(), bogdy.fps), (None, None));
        assert_eq!(bogdy.system, "Linux");
        assert!(report.builds[3].upcoming && !report.builds[3].verified);
        assert_eq!(report.fetched, 7);
    }

    #[test]
    fn a_changed_site_is_an_error() {
        assert!(parse("<html>new design</html>", 0).is_err());
        assert!(parse("window.BUILDWATCH_DATA = {\"projects\": []};", 0).is_err());
        assert!(parse("window.BUILDWATCH_DATA = {\"builds\": [1]};", 0).is_err());
    }
}
