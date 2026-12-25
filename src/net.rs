//! GitHub's releases API, checked downloads and unpacking.

use anyhow::{Context as _, Result, bail};
use sha2::{Digest as _, Sha256};
use std::{
    io::{Read, Write as _},
    path::Path,
    time::Duration,
};

/// One downloadable file of a release.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Asset {
    pub tag: String,
    pub prerelease: bool,
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    /// The release's notes (Markdown), its publishing time and its web page.
    pub notes: String,
    pub published: String,
    pub page: String,
}

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(concat!(
            env!("CARGO_PKG_NAME"),
            "/",
            env!("CARGO_PKG_VERSION")
        ))
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(20)))
        .build()
        .into()
}

/// Whether GitHub refused because the repository is blocked for legal reasons.
pub fn blocked(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<ureq::Error>(),
        Some(ureq::Error::StatusCode(451))
    )
}

/// The releases of `repo`, newest first, that have an asset `wanted` accepts.
pub fn releases(repo: &str, wanted: fn(&str) -> bool) -> Result<Vec<Asset>> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let body = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .with_context(|| format!("asking GitHub for {repo}'s releases"))?
        .into_body()
        .read_to_string()?;
    parse_releases(&body, wanted)
}

pub fn parse_releases(json: &str, wanted: fn(&str) -> bool) -> Result<Vec<Asset>> {
    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
        prerelease: bool,
        draft: bool,
        assets: Vec<File>,
        body: Option<String>,
        published_at: Option<String>,
        html_url: Option<String>,
    }
    #[derive(serde::Deserialize)]
    struct File {
        name: String,
        browser_download_url: String,
        size: u64,
        digest: Option<String>,
    }
    let releases: Vec<Release> = serde_json::from_str(json)?;
    Ok(releases
        .into_iter()
        .filter(|r| !r.draft)
        .filter_map(|r| {
            let file = r.assets.into_iter().find(|a| wanted(&a.name))?;
            // the tag and name become paths
            let safe = |s: &str| !s.is_empty() && !s.contains(['/', '\\']) && !s.starts_with('.');
            if !safe(&r.tag_name) || !safe(&file.name) {
                return None;
            }
            Some(Asset {
                tag: r.tag_name,
                prerelease: r.prerelease,
                sha256: file.digest?.strip_prefix("sha256:")?.to_owned(),
                name: file.name,
                url: file.browser_download_url,
                size: file.size,
                notes: r.body.unwrap_or_default(),
                published: r.published_at.unwrap_or_default(),
                page: r.html_url.unwrap_or_default(),
            })
        })
        .collect())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads `asset` to `to`, checking the digest GitHub gave for it.
pub fn download(asset: &Asset, to: &Path, progress: &mut dyn FnMut(u64)) -> Result<()> {
    let digest =
        fetch(&asset.url, to, progress).with_context(|| format!("downloading {}", asset.name))?;
    if digest != asset.sha256 {
        let _ = std::fs::remove_file(to);
        bail!("{} did not match its checksum", asset.name);
    }
    Ok(())
}

/// Downloads `url` to `to` and gives the file's SHA-256.
pub fn fetch(url: &str, to: &Path, progress: &mut dyn FnMut(u64)) -> Result<String> {
    let body = agent().get(url).call()?.into_body();
    copy_hashed(body.into_reader(), to, progress)
}

fn copy_hashed(mut from: impl Read, to: &Path, progress: &mut dyn FnMut(u64)) -> Result<String> {
    let mut file =
        std::fs::File::create(to).with_context(|| format!("creating {}", to.display()))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        let read = from.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
        file.write_all(&buffer[..read])?;
        done += read as u64;
        progress(done);
    }
    Ok(hex(&hash.finalize()))
}

/// Unpacks a zip into `to`. `extract` refuses entries that point outside it.
pub fn unzip(zip: &Path, to: &Path) -> Result<()> {
    zip::ZipArchive::new(std::fs::File::open(zip)?)?
        .extract(to)
        .with_context(|| format!("unpacking {}", zip.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_without_a_wanted_checked_asset_are_left_out() {
        let file = |name: &str, digest: &str| {
            format!(r#"{{"name":"{name}","browser_download_url":"u","size":1,"digest":{digest}}}"#)
        };
        let release = |tag: &str, pre: bool, files: &[String]| {
            format!(
                r#"{{"tag_name":"{tag}","prerelease":{pre},"draft":false,"assets":[{}]}}"#,
                files.join(",")
            )
        };
        let json = format!(
            "[{},{},{},{}]",
            release(
                "v2-rc",
                true,
                &[
                    file("a-windows-FULL.zip", "null"),
                    file("a-linux-FULL.zip", "\"sha256:ab\"")
                ]
            ),
            release(
                "v1-win",
                false,
                &[file("b-windows-FULL.zip", "\"sha256:cd\"")]
            ),
            release("../x", false, &[file("e-linux-FULL.zip", "\"sha256:cd\"")]),
            release("v1", false, &[file("c-linux-FULL.zip", "\"sha256:ef\"")]),
        );
        let found = parse_releases(&json, |n| n.ends_with("-linux-FULL.zip")).unwrap();
        let tags: Vec<(&str, bool, &str)> = found
            .iter()
            .map(|a| (a.tag.as_str(), a.prerelease, a.sha256.as_str()))
            .collect();
        assert_eq!(tags, [("v2-rc", true, "ab"), ("v1", false, "ef")]);
    }
}
