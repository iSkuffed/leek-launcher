//! The launcher updating itself from its own site, the way the author's
//! Skratch does: the release's `SHA256SUMS` is signed with a minisign key, and
//! a download only goes in once that signature and then the file's checksum
//! both match. Ported from Skratch's `src/update.rs`.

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

/// What the newest release is: its version, page and files, in the shape of
/// GitHub's release JSON. It is on the launcher's own site, so the code and the
/// downloads can move without leaving anyone behind.
const LATEST: &str = "https://leek-launcher.leeklauncher.workers.dev/latest.json";
/// The public half of the key that signs `SHA256SUMS`.
const PUBLIC_KEY: &str = "RWSpcZGwYdqKztk+a3RJcj0/No6dHOP74q1/j6NVGwxr8cAcjMihHFEf";
const SUMS: &str = if cfg!(windows) {
    "SHA256SUMS-windows"
} else {
    "SHA256SUMS"
};
/// The release file an update is taken from ends with this.
const ASSET_END: &str = if cfg!(windows) {
    "windows-x86_64.zip"
} else {
    "x86_64.AppImage"
};

/// Set at build time by a package to the name of whatever updates the launcher
/// there; such a build is told of a new version but never replaces itself.
pub const PACKAGED: Option<&str> = option_env!("LEEK_LAUNCHER_PACKAGED");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Without the leading "v", like "0.2.0".
    pub version: String,
    /// The page to download the release from by hand.
    pub page: String,
    /// File name and download link of every file in the release.
    assets: Vec<(String, String)>,
}

pub enum Msg {
    /// A newer release than this build is out.
    Available(Release),
    /// This build is the newest.
    UpToDate,
    /// The site could not be asked, or its answer not read.
    CheckFailed(String),
    Log(String),
    /// The new version is in place and starts once this one closes.
    Installed,
    Failed(String),
}

/// The file this copy runs from, when an update can replace it: the AppImage
/// on Linux, the exe on Windows. A Linux build run from cargo, or one a package
/// manager installed, has none, so it can only point at the release page.
pub fn target() -> Option<PathBuf> {
    if !cfg!(target_arch = "x86_64") || PACKAGED.is_some() {
        return None; // the only builds released; packages update themselves
    }
    #[cfg(windows)]
    let path = std::env::current_exe().ok();
    #[cfg(not(windows))]
    let path = own_appimage(
        std::env::var_os("APPIMAGE").map(PathBuf::from),
        std::env::var_os("APPDIR").map(PathBuf::from),
        std::env::current_exe().ok(),
    );
    path.filter(|path| path.is_file() && replaceable(path))
}

/// The installer puts the exe in the user's own folder.
#[cfg(windows)]
fn replaceable(_path: &Path) -> bool {
    true
}

/// Whether the folder lets us put a new file over `path`; an AppImage in a
/// system folder or on a read-only disk only gets the release page link.
#[cfg(not(windows))]
fn replaceable(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    path.parent()
        .and_then(|dir| std::ffi::CString::new(dir.as_os_str().as_bytes()).ok())
        // SAFETY: a NUL-terminated path, only read
        .is_some_and(|dir| unsafe { libc::access(dir.as_ptr(), libc::W_OK) } == 0)
}

#[cfg(not(windows))]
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

/// Removes the exe an update moved aside; Windows could not delete it while it
/// ran.
pub fn tidy() {
    #[cfg(windows)]
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(exe.with_extension("exe.old"));
    }
}

/// Called last thing in `main`, once the window has closed: starts the new
/// copy if an update was installed.
pub fn relaunch_if_asked() {
    let program = RELAUNCH.lock().ok().and_then(|mut slot| slot.take());
    if let Some(program) = program {
        let _ = Command::new(program).spawn();
    }
}

fn latest() -> Result<Option<Release>> {
    // a missing file is an error, not "up to date": that would hide a move
    let release = parse(&fetch_text(LATEST)?)?;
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
    let name = format!("{ID}-{}-{ASSET_END}", release.version);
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
#[cfg(not(windows))]
fn swap(part: &Path, target: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(part, fs::Permissions::from_mode(0o755))?;
    fs::rename(part, target).context("put the new version in place")
}

/// Windows will not overwrite a running exe but will rename it, so the old one
/// moves aside (`tidy` removes it at the next start).
#[cfg(windows)]
fn swap(part: &Path, target: &Path) -> Result<()> {
    let fresh = target.with_extension("exe.new");
    let unpacked = (|| -> Result<()> {
        let mut zip = zip::ZipArchive::new(fs::File::open(part)?)?;
        let file = format!("{ID}/{ID}.exe");
        let mut exe = zip
            .by_name(&file)
            .with_context(|| format!("no {file} in the download"))?;
        std::io::copy(&mut exe, &mut fs::File::create(&fresh)?)?;
        Ok(())
    })();
    if let Err(error) = unpacked {
        let _ = fs::remove_file(&fresh);
        return Err(error).context("unpack the new version");
    }
    let old = target.with_extension("exe.old");
    let _ = fs::remove_file(&old);
    fs::rename(target, &old).context("move the running copy aside")?;
    if let Err(error) = fs::rename(&fresh, target) {
        let _ = fs::rename(&old, target);
        let _ = fs::remove_file(&fresh);
        return Err(error).context("put the new version in place");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_download_takes_the_exes_place_and_the_old_one_moves_aside() {
        let dir = tempfile::tempdir().unwrap();
        let (part, exe) = (dir.path().join("part"), dir.path().join("l.exe"));
        let mut zip = zip::ZipWriter::new(fs::File::create(&part).unwrap());
        zip.start_file(
            format!("{ID}/{ID}.exe"),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        std::io::Write::write_all(&mut zip, b"new").unwrap();
        zip.finish().unwrap();
        fs::write(&exe, "old").unwrap();
        swap(&part, &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(fs::read(exe.with_extension("exe.old")).unwrap(), b"old");
    }

    #[cfg(not(windows))]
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

    /// A package's build (`LEEK_LAUNCHER_PACKAGED=deb`, rpm, flatpak) never
    /// replaces its own file, whatever the environment says; run with the
    /// variable set to see it: `LEEK_LAUNCHER_PACKAGED=package cargo test`.
    #[test]
    fn a_packaged_build_leaves_updating_to_its_package_manager() {
        if PACKAGED.is_some() {
            assert_eq!(target(), None);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn only_an_appimage_in_a_writable_folder_is_replaced() {
        assert!(replaceable(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("x").as_path()
        ));
        assert!(!replaceable(Path::new("/proc/version")));
    }

    /// A fixture signed with the release key.
    const SIGNED: &str = "abc123  leek-launcher-9.9.9-x86_64.AppImage\n";
    const SIGNATURE: &str = "untrusted comment: signature from minisign secret key
RUSpcZGwYdqKzlk2/e2uLXxAI98fYNQ4nyg8IP09kFTd5vut5C9eir9tJMVSgIHI5dtkbHSSmg4ZwfiFZHU6E+MiW7pTxlcnpgE=
trusted comment: fixture
UQ57HpBjmw6N4P1454f9kfMdNaGCufZfe0wE9mVKXKwpm8EtyzsMPEwRpXYGHOII3Udi+ngm4aFVFGeTnYqtBg==
";

    #[test]
    fn only_a_signed_checksum_list_passes() {
        verify(SIGNED, SIGNATURE).unwrap();
        let tampered = SIGNED.replace("abc123", "abc124");
        assert!(verify(&tampered, SIGNATURE).is_err());
        assert!(verify(SIGNED, "not a signature").is_err());
        assert_eq!(
            expected_hash(SIGNED, "leek-launcher-9.9.9-x86_64.AppImage").as_deref(),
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

    /// Takes the published update for this system the way the launcher does,
    /// signature, checksum and swap included. `cargo test -- --ignored`
    #[test]
    #[ignore = "network"]
    fn the_published_update_installs() {
        let release = parse(&fetch_text(LATEST).unwrap()).unwrap();
        assert!(release.page.starts_with("https://"));
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("launcher.exe");
        fs::write(&target, "old").unwrap();
        fetch_and_swap(&release, &target, &mut |_| {}).unwrap();
        assert!(fs::metadata(&target).unwrap().len() > 1_000_000);
    }
}
