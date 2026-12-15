//! PortWatch VI's ranking of GTA VI port builds and its news log, read from the
//! public page at portwatch.online, so nobody has to open the site (and its ads).
//! One request, kept on disk, asked again at most once an hour.

use anyhow::{Context as _, Result, bail};
use std::path::Path;

pub const URL: &str = "https://portwatch.online/";
const CACHE: &str = "portwatch.json";
/// How long a saved copy is good for, in seconds.
pub const FRESH: u64 = 3600;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Build {
    pub name: String,
    /// The project's page, when it has a public one.
    pub link: Option<String>,
    /// PortWatch's own line: ray tracing, GPU makers, repository.
    pub about: String,
    /// 0 to 100, PortWatch's progress score.
    pub score: f32,
    pub fps: f32,
    pub testers: u32,
    /// "Lab Active", "Playable", "Private", "Retired", "Offline", "Tracked", "Watchlist".
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Story {
    pub tag: String,
    pub date: String,
    pub title: String,
    pub summary: String,
    pub sources: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Report {
    /// When it was read, in seconds since 1970.
    pub fetched: u64,
    pub builds: Vec<Build>,
    pub stories: Vec<Story>,
}

pub fn load(state: &Path) -> Option<Report> {
    serde_json::from_slice(&std::fs::read(state.join(CACHE)).ok()?).ok()
}

pub fn fetch(state: &Path, now: u64) -> Result<Report> {
    let html = crate::net::agent()
        .get(URL)
        .call()
        .context("asking portwatch.online")?
        .into_body()
        .read_to_string()?;
    let report = parse(&html, now)?;
    // a copy that cannot be kept only costs the next start a request
    let _ = std::fs::write(state.join(CACHE), serde_json::to_vec(&report)?);
    Ok(report)
}

pub fn parse(html: &str, now: u64) -> Result<Report> {
    let builds: Vec<Build> = html
        .split("<tr id=\"row-")
        .skip(1)
        .filter_map(|row| build(row.split("</tr>").next()?))
        .collect();
    let stories = html
        .split("<article class=\"news-item\">")
        .skip(1)
        .filter_map(|item| story(item.split("</article>").next()?))
        .collect();
    // a redesigned page must show as an error, not as an empty list
    if builds.is_empty() {
        bail!("portwatch.online has changed its layout, so its list could not be read");
    }
    Ok(Report {
        fetched: now,
        builds,
        stories,
    })
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    Some(&text[from..from + text[from..].find(end)?])
}

fn attribute(row: &str, name: &str) -> Option<String> {
    between(row, &format!("data-{name}=\""), "\"").map(unescape)
}

/// The words of some HTML: tags dropped, entities read.
fn plain(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    unescape(out.trim())
}

fn unescape(text: &str) -> String {
    text.replace("&#x27;", "'")
        .replace("&#039;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn build(row: &str) -> Option<Build> {
    let status = between(row, "class=\"status ", "</span>")?;
    let link = between(row, "class=\"pname\"><a href=\"", "\"")
        .map(unescape)
        .filter(|link| link.starts_with("https://"));
    Some(Build {
        name: plain(between(row, "class=\"pname\">", "</span>")?),
        link,
        about: plain(between(row, "class=\"ptype\">", "</span>")?),
        score: attribute(row, "score")?.parse().ok()?,
        fps: attribute(row, "fps")?.parse().ok()?,
        testers: attribute(row, "testers")?.parse().ok()?,
        status: plain(status.split_once("\">")?.1),
    })
}

fn story(item: &str) -> Option<Story> {
    let meta = between(item, "class=\"news-meta\">", "</div>")?;
    let mut sources = Vec::new();
    let mut rest = between(item, "class=\"news-sources\">", "</div>").unwrap_or_default();
    while let Some(link) = between(rest, "<a href=\"", "\"") {
        let end = rest.find("</a>")? + 4;
        if link.starts_with("https://") {
            let name = plain(between(&rest[..end], ">", "</a>")?);
            sources.push((name.trim_end_matches('↗').trim().to_owned(), unescape(link)));
        }
        rest = &rest[end..];
    }
    Some(Story {
        tag: plain(between(meta, "class=\"news-tag\">", "</span>")?),
        date: plain(meta.rsplit_once("<span>")?.1),
        title: plain(between(item, "<h3>", "</h3>")?),
        summary: plain(between(item, "<p>", "</p>")?),
        sources,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = r##"<tbody><tr id="row-vodka" data-tags="lab" data-score="93.8" data-testers="637" data-fps="33" data-name="vodka"><td class="rank">01</td><td><div class="project-id"><div><span class="pname"><a href="https://github.com/skuza-oss/vodka" target="_blank" rel="noopener">vodka</a></span><span class="ptype">RT off · AMD/NVIDIA · skuza-oss/vodka</span></div></div></td><td><span class="status tracked">Lab Active</span></td></tr>
<tr id="row-gimmzy" data-score="85.3" data-testers="86" data-fps="24.5"><td><span class="pname">Gimmzy</span><span class="ptype">RT off · NVIDIA</span></td><td><span class="status private">Private</span></td></tr></tbody>
<article class="news-item"><div class="news-icon"><svg><use href="#i-news"/></svg></div><div><div class="news-meta"><span class="news-tag">Takedown</span><span>2026-12-11</span></div><h3>Take-Two&#x27;s notice &amp; more</h3><p>The owner says so.</p><div class="news-sources"><a href="https://en.gamegpu.com/x" target="_blank" rel="noopener">GameGPU ↗</a><a href="http://bad.example/">Bad</a></div></div></article>"##;

    #[test]
    fn reads_builds_and_news() {
        let report = parse(PAGE, 7).unwrap();
        assert_eq!(report.builds.len(), 2);
        let vodka = &report.builds[0];
        assert_eq!(
            (vodka.name.as_str(), vodka.score, vodka.fps),
            ("vodka", 93.8, 33.0)
        );
        assert_eq!(vodka.testers, 637);
        assert_eq!(vodka.status, "Lab Active");
        assert_eq!(
            vodka.link.as_deref(),
            Some("https://github.com/skuza-oss/vodka")
        );
        assert_eq!(report.builds[1].link, None);
        let story = &report.stories[0];
        assert_eq!(story.title, "Take-Two's notice & more");
        assert_eq!(
            (story.tag.as_str(), story.date.as_str()),
            ("Takedown", "2026-12-11")
        );
        // only https links are kept
        assert_eq!(
            story.sources,
            [("GameGPU".to_owned(), "https://en.gamegpu.com/x".to_owned())]
        );
    }

    #[test]
    fn a_changed_page_is_an_error() {
        assert!(parse("<html>new design</html>", 0).is_err());
    }
}
