//! The launcher updating itself from its GitHub releases, the way the author's
//! Skratch does: the release's `SHA256SUMS` is signed with a minisign key, and
//! a download only goes in once that signature and then the file's checksum
//! both match. Ported from Skratch's `src/update.rs`, without its Windows half.

use crate::{ID, NAME, net};
use anyhow::{Context, Result, anyhow, ensure};
use minisign_verify::{PublicKey, Signature};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, mpsc::Sender},
    thread,
};

/// Where the launcher's releases are.
const REPO: &str = "iSkuffed/leek-launcher";
/// The public half of the key that signs `SHA256SUMS`: Skratch's for now.
const PUBLIC_KEY: &str = "RWQGrygv3mQRcG7ujO4X5W47C2QW99SjnfY/z1+Fs5JI1v5WZJtC/Fi5";
const SUMS: &str = "SHA256SUMS";

/// Set at build time by a package to the name of whatever updates the launcher
/// there; such a build never asks GitHub for a new version.
pub const PACKAGED: Option<&str> = option_env!("LEEK_LAUNCHER_PACKAGED");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Without the leading "v", like "0.2.0".
    pub version: String,
    /// The release's page on GitHub.
    pub page: String,
    /// File name and download link of every file in the release.
    assets: Vec<(String, String)>,
}

pub enum Msg {
    /// A newer release than this build is out.
    Available(Release),
    /// This build is the newest, or there is no release at all.
    UpToDate,
    /// GitHub could not be asked, or its answer not read.
    CheckFailed(String),
    Log(String),
    /// The new version is in place and starts once this one closes.
    Installed,
    Failed(String),
}

/// The AppImage this copy runs from, which an update can replace. A build run
/// from cargo, or one a package manager installed, has none, so it can only
/// point at the release page.
pub fn target() -> Option<PathBuf> {
    if !cfg!(target_arch = "x86_64") || PACKAGED.is_some() {
        return None; // the only builds released; packages update themselves
    }
    let path = own_appimage(
        std::env::var_os("APPIMAGE").map(PathBuf::from),
        std::env::var_os("APPDIR").map(PathBuf::from),
        std::env::current_exe().ok(),
    );
    path.filter(|path| path.is_file() && replaceable(path))
}

/// Whether the folder lets us put a new file over `path`; an AppImage in a
/// system folder or on a read-only disk only gets the release page link.
fn replaceable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    path.parent()
        .and_then(|dir| std::ffi::CString::new(dir.as_os_str().as_bytes()).ok())
        // SAFETY: a NUL-terminated path, only read
        .is_some_and(|dir| unsafe { libc::access(dir.as_ptr(), libc::W_OK) } == 0)
}

/// `APPIMAGE` is inherited by everything an AppImage starts, so it only names
/// our own file when this program runs from inside that AppImage's mount
/// (`APPDIR`). Otherwise a launcher started from another AppImage (a terminal,
/// an editor) would update that one instead.
fn own_appimage(
    appimage: Option<PathBuf>,
    appdir: Option<PathBuf>,
    exe: Option<PathBuf>,
) -> Option<PathBuf> {
    let (appdir, exe) = (appdir?, exe?);
    exe.starts_with(&appdir).then_some(appimage?)
}

/// Looks for a newer release on a background thread and sends what it found.
pub fn check(tx: Sender<Msg>, wake: Arc<dyn Fn() + Send + Sync>) {
    thread::spawn(move || {
        let _ = tx.send(match latest() {
            Ok(Some(release)) => Msg::Available(release),
            Ok(None) => Msg::UpToDate,
            Err(error) => Msg::CheckFailed(format!("{error:#}")),
        });
        wake();
    });
}

/// Downloads `release` and puts it in place of `target` on a background thread.
/// The running copy carries on as it is until it closes, and the new one is
/// then started (see `relaunch_if_asked`).
pub fn install(
    release: Release,
    target: PathBuf,
    tx: Sender<Msg>,
    wake: Arc<dyn Fn() + Send + Sync>,
) {
    thread::spawn(move || {
        let send = |msg: Msg| {
            let _ = tx.send(msg);
            wake();
        };
        let mut log = |line: String| send(Msg::Log(line));
        match fetch_and_swap(&release, &target, &mut log) {
            Ok(()) => {
                if let Ok(mut relaunch) = RELAUNCH.lock() {
                    *relaunch = Some(target);
                }
                send(Msg::Installed);
            }
            Err(error) => send(Msg::Failed(format!("{error:#}"))),
        }
    });
}

static RELAUNCH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Called last thing in `main`, once the window has closed: starts the new
/// copy if an update was installed.
pub fn relaunch_if_asked() {
    let program = RELAUNCH.lock().ok().and_then(|mut slot| slot.take());
    if let Some(program) = program {
        let _ = Command::new(program).spawn();
    }
}

fn latest() -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut response = match net::agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(response) => response,
        // no release yet, or no repository: nothing newer than this
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let text = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()?;
    let release = parse(&text)?;
    Ok(newer(&release.version, env!("CARGO_PKG_VERSION")).then_some(release))
}

fn parse(json: &str) -> Result<Release> {
    let release: serde_json::Value = serde_json::from_str(json)?;
    let tag = release["tag_name"]
        .as_str()
        .context("the release has no tag")?;
    let assets = release["assets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|asset| {
            let name = asset["name"].as_str()?;
            let url = asset["browser_download_url"].as_str()?;
            Some((name.to_owned(), url.to_owned()))
        })
        .collect();
    Ok(Release {
        version: tag.trim_start_matches('v').to_owned(),
        page: release["html_url"].as_str().unwrap_or_default().to_owned(),
        assets,
    })
}

/// Whether `latest` is a higher dotted version than `current` ("0.10.0" beats
/// "0.9.3"). Anything that is not plain numbers, like "0.2.0-beta", is never
/// offered.
fn newer(latest: &str, current: &str) -> bool {
    let parts = |version: &str| {
        version
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect::<Option<Vec<_>>>()
    };
    matches!((parts(latest), parts(current)), (Some(a), Some(b)) if a > b)
}

impl Release {
    fn url(&self, file: &str) -> Result<&str> {
        self.assets
            .iter()
            .find(|(name, _)| name == file)
            .map(|(_, url)| url.as_str())
            .with_context(|| format!("the release has no {file}"))
    }
}

fn fetch_text(url: &str) -> Result<String> {
    Ok(net::agent()
        .get(url)
        .call()?
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()?)
}

/// Checks that `sums` was signed with the project's key.
fn verify(sums: &str, signature: &str) -> Result<()> {
    let key = PublicKey::from_base64(PUBLIC_KEY).map_err(|e| anyhow!("{e}"))?;
    let signature = Signature::decode(signature).map_err(|e| anyhow!("{e}"))?;
    key.verify(sums.as_bytes(), &signature, false)
        .map_err(|_| anyhow!("the release's signature does not match, so it was not installed"))
}

fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

fn fetch_and_swap(release: &Release, target: &Path, log: &mut dyn FnMut(String)) -> Result<()> {
    let name = format!("{ID}-{}-x86_64.AppImage", release.version);
    log("Checking the release signature...".to_owned());
    let sums = fetch_text(release.url(SUMS)?)?;
    let signature = fetch_text(release.url(&format!("{SUMS}.minisig"))?)?;
    verify(&sums, &signature)?;
    let want =
        expected_hash(&sums, &name).with_context(|| format!("no checksum listed for {name}"))?;
    // next to the target, so the final rename never crosses file systems
    let dir = target.parent().context("the program has no folder")?;
    let part = dir.join(format!(".{ID}-update.part"));
    let result = (|| {
        let mut shown = 0;
        let got = net::fetch(release.url(&name)?, &part, &mut |done| {
            if done - shown >= 2 * 1024 * 1024 {
                shown = done;
                log(format!("Downloading {NAME}: {} MB", done / 1_000_000));
            }
        })
        .with_context(|| format!("download into {}", dir.display()))?;
        ensure!(got == want, "the download failed its checksum");
        swap(&part, target)
    })();
    let _ = fs::remove_file(&part);
    result
}

/// Linux lets a running AppImage be renamed over; the old one stays mounted
/// until it exits.
fn swap(part: &Path, target: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(part, fs::Permissions::from_mode(0o755))?;
    fs::rename(part, target).context("put the new version in place")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_appimage_we_run_inside_counts() {
        let p = |s: &str| Some(PathBuf::from(s));
        let ours = own_appimage(
            p("/home/a/L.AppImage"),
            p("/tmp/.mount_LX"),
            p("/tmp/.mount_LX/usr/bin/l"),
        );
        assert_eq!(ours, p("/home/a/L.AppImage"));
        // started from another AppImage's terminal: its variables are inherited
        let theirs = own_appimage(
            p("/home/a/Editor.AppImage"),
            p("/tmp/.mount_EditorY"),
            p("/home/a/l/target/release/l"),
        );
        assert_eq!(theirs, None);
        assert_eq!(own_appimage(None, None, p("/usr/bin/l")), None);
    }

    #[test]
    fn only_an_appimage_in_a_writable_folder_is_replaced() {
        assert!(replaceable(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("x").as_path()
        ));
        assert!(!replaceable(Path::new("/proc/version")));
    }

    /// Skratch's fixture, signed with the release key.
    const SIGNED: &str = "abc123  Skratch-9.9.9-x86_64.AppImage\n";
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key
RUQGrygv3mQRcCpHx3G5VSvSQREJLFIfG4JJPU88lemffYKOhIx6xxS1C7lP58somkFz5YQ3iifOcEsub31iJYrWYBwkFZSQWw0=
trusted comment: fixture
Wtwk4kWIFvCu71sil4/MoTNK8YESmNrsWlEEaIXRylqLnMNWUzFZ5a4oFs5I/XCU/PWsgxm0O78OoR+fDpKsBA==
";

    #[test]
    fn only_a_signed_checksum_list_passes() {
        verify(SIGNED, SIGNATURE).unwrap();
        let tampered = SIGNED.replace("abc123", "abc124");
        assert!(verify(&tampered, SIGNATURE).is_err());
        assert!(verify(SIGNED, "not a signature").is_err());
        assert_eq!(
            expected_hash(SIGNED, "Skratch-9.9.9-x86_64.AppImage").as_deref(),
            Some("abc123")
        );
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.2.0", "0.1.0"));
        assert!(newer("0.10.0", "0.9.3"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(!newer("0.2.0-beta", "0.1.0"));
    }

    #[test]
    fn a_release_listing_gives_version_page_and_files() {
        let json = r#"{"tag_name":"v0.2.0","html_url":"https://example.invalid/v0.2.0",
            "assets":[{"name":"SHA256SUMS","browser_download_url":"https://example.invalid/sums"}]}"#;
        let release = parse(json).unwrap();
        assert_eq!(release.version, "0.2.0");
        assert!(release.page.ends_with("/v0.2.0"));
        assert_eq!(
            release.url("SHA256SUMS").unwrap(),
            "https://example.invalid/sums"
        );
        assert!(release.url("missing").is_err());
    }

    /// Asks the real GitHub for a repository that is not there.
    /// `cargo test -- --ignored`
    #[test]
    #[ignore = "network"]
    fn a_missing_repository_reads_as_up_to_date() {
        assert_eq!(latest().unwrap(), None);
    }
}
