//! VISE, the script extender (<https://github.com/letilav0/VISE>), installed
//! into LARP's `bin/` by the rules of its `docs/launcher-integration.md`: the
//! user's config, scripts and switched-off plugins stay as they were.

use crate::net::{self, Asset};
use anyhow::{Context as _, Result, bail};
use sha2::{Digest as _, Sha256};
use std::path::{Component, Path, PathBuf};

pub const REPO: &str = "letilav0/VISE";

/// VISE's releases, newest first.
pub fn releases() -> Result<Vec<Asset>> {
    net::releases(REPO, is_runner_bundle)
}

/// The Windows bundle: LARP runs under Proton.
pub fn is_runner_bundle(name: &str) -> bool {
    name.starts_with("VISE-Runner-Bundle-") && name.ends_with("-windows-x64.zip")
}

const PROXY: &str = "xinput1_4.dll";
const PROXY_OFF: &str = "xinput1_4.dll.off";

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Missing,
    Installed {
        version: Option<String>,
        enabled: bool,
    },
}

pub fn state(bin: &Path) -> State {
    let enabled = bin.join(PROXY).is_file();
    if !bin.join("vise_core.dll").is_file() || !(enabled || bin.join(PROXY_OFF).is_file()) {
        return State::Missing;
    }
    let version = std::fs::read_to_string(bin.join("vise-bundle.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|manifest| Some(manifest.get("version")?.as_str()?.to_owned()));
    State::Installed { version, enabled }
}

/// VISE's own on/off switch: the proxy DLL's name.
pub fn set_enabled(bin: &Path, enabled: bool) -> Result<()> {
    let (from, to) = if enabled {
        (PROXY_OFF, PROXY)
    } else {
        (PROXY, PROXY_OFF)
    };
    if super::running() {
        bail!("close the game first");
    }
    if bin.join(to).exists() {
        bail!("{to} is already there; not overwriting it");
    }
    std::fs::rename(bin.join(from), bin.join(to))?;
    Ok(())
}

/// Downloads the bundle into `work`, checks it and installs it into `bin`.
pub fn install(
    asset: &Asset,
    bin: &Path,
    work: &Path,
    progress: &mut dyn FnMut(u64),
) -> Result<String> {
    if super::running() {
        bail!("close the game first");
    }
    let _ = std::fs::remove_dir_all(work);
    std::fs::create_dir_all(work)?;
    let result = (|| {
        let zip = work.join(&asset.name);
        net::download(asset, &zip, progress)?;
        let unpacked = work.join("unpacked");
        net::unzip(&zip, &unpacked)?;
        let stem = asset.name.trim_end_matches(".zip");
        install_bundle(&unpacked.join(stem), bin)?;
        Ok(format!("VISE {} installed", asset.tag))
    })();
    let _ = std::fs::remove_dir_all(work);
    result
}

/// The bundle's files listed in its `SHA256SUMS.txt`, all verified.
fn verified_files(bundle: &Path) -> Result<Vec<PathBuf>> {
    let sums = std::fs::read_to_string(bundle.join("SHA256SUMS.txt"))
        .context("the bundle has no SHA256SUMS.txt")?;
    let mut files = Vec::new();
    for line in sums.lines().filter(|l| !l.trim().is_empty()) {
        let (sum, name) = line
            .split_once(char::is_whitespace)
            .context("bad SHA256SUMS.txt line")?;
        let name = Path::new(name.trim_start().trim_start_matches('*'));
        if !name
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        {
            bail!("the bundle lists a path outside itself: {}", name.display());
        }
        let path = bundle.join(name);
        if !path.symlink_metadata()?.is_file() {
            bail!("{} is not a plain file", name.display());
        }
        if net::hex(&Sha256::digest(std::fs::read(&path)?)) != sum.to_ascii_lowercase() {
            bail!("{} did not match its checksum", name.display());
        }
        files.push(
            name.components()
                .filter(|c| matches!(c, Component::Normal(_)))
                .collect(),
        );
    }
    Ok(files)
}

fn install_bundle(bundle: &Path, bin: &Path) -> Result<()> {
    let files = verified_files(bundle)?;
    for required in [PROXY, "vise_core.dll"] {
        if !files.iter().any(|f| f == Path::new(required)) {
            bail!("the bundle has no {required}");
        }
    }
    // someone else's XInput proxy is kept for the user to put back
    let ours = bin.join("vise_core.dll").is_file();
    if !ours && bin.join(PROXY).is_file() {
        keep_copy(&bin.join(PROXY))?;
    }
    for name in files {
        let Some(target) = target(&name, bin) else {
            continue;
        };
        let source = bundle.join(&name);
        if target.exists()
            && name.starts_with("scripts")
            && std::fs::read(&target)? != std::fs::read(&source)?
        {
            keep_copy(&target)?;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // copied beside and renamed, so a failure leaves no half-written DLL
        let mut temp = target.clone().into_os_string();
        temp.push(".new");
        std::fs::copy(&source, &temp)?;
        std::fs::rename(&temp, &target).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// A Luau script in `scripts/`; switched off, it ends in `.luau.off`.
#[derive(Debug, PartialEq, Eq)]
pub struct Script {
    /// The file name without `.luau` or `.off`.
    pub name: String,
    pub enabled: bool,
    /// Its first comment line.
    pub about: String,
}

/// The scripts directly in `bin/scripts`, by name; `lib/` and `examples/` are not looked at.
pub fn scripts(bin: &Path) -> Vec<Script> {
    let Ok(entries) = std::fs::read_dir(bin.join("scripts")) else {
        return Vec::new();
    };
    let mut found: Vec<Script> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .filter_map(|e| {
            let file = e.file_name().into_string().ok()?;
            let (name, enabled) = match file.strip_suffix(".luau") {
                Some(name) => (name, true),
                None => (file.strip_suffix(".luau.off")?, false),
            };
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            Some(Script { name: name.to_owned(), enabled, about: first_comment(&text) })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The first `--` comment line that is not a `--!` directive.
fn first_comment(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| l.starts_with("--") && !l.starts_with("--!"))
        .map(|l| l.trim_start_matches('-').trim().to_owned())
        .unwrap_or_default()
}

/// Switches a script on or off by renaming it, `.luau` and `.luau.off`.
pub fn set_script(bin: &Path, name: &str, enabled: bool) -> Result<()> {
    if name.is_empty() || name.contains(['/', '\\']) || name.starts_with('.') {
        bail!("{name} is not a script name");
    }
    let dir = bin.join("scripts");
    let (on, off) = (dir.join(format!("{name}.luau")), dir.join(format!("{name}.luau.off")));
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if to.exists() {
        bail!("{} is already there", to.display());
    }
    std::fs::rename(&from, &to).with_context(|| format!("renaming {}", from.display()))
}

/// Where a bundle file goes, or `None` to leave it out.
fn target(name: &Path, bin: &Path) -> Option<PathBuf> {
    // Windows writes the parts apart with a backslash
    let text: &str = &name.to_str()?.replace('\\', "/");
    let top = text.split('/').next()?;
    let wanted = matches!(
        top,
        "profiles" | "plugins" | "scripts" | "mods" | "licenses"
    ) || text.ends_with(".dll")
        || matches!(text, "vise.ini" | "vise-bundle.json");
    if !wanted {
        return None;
    }
    let target = bin.join(name);
    let user_file = matches!(
        text,
        "vise.ini" | "plugins/vise-menu-settings.json" | "plugins/vise-mnk.ini"
    ) || text.starts_with("plugins/locales/")
        || top == "mods";
    if user_file && target.exists() {
        return None;
    }
    // switched off stays switched off, and is updated where it lies
    if text == PROXY && !target.exists() && bin.join(PROXY_OFF).exists() {
        return Some(bin.join(PROXY_OFF));
    }
    if let Some(plugin) = text
        .strip_prefix("plugins/")
        .filter(|p| p.ends_with(".asi"))
        && !target.exists()
    {
        for off in [
            format!("plugins/{plugin}.off"),
            format!("plugins/.disabled/{plugin}"),
        ] {
            if bin.join(&off).exists() {
                return Some(bin.join(off));
            }
        }
    }
    Some(target)
}

/// Copies a file to the first free `<name>.pre-vise.bak`.
fn keep_copy(path: &Path) -> Result<()> {
    let base = format!("{}.pre-vise.bak", path.display());
    let backup = std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .map(PathBuf::from)
        .find(|p| !p.exists())
        .context("no free backup name")?;
    std::fs::copy(path, backup)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, name: &str, text: &str) {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("scratch")
            .join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bundle(dir: &Path, files: &[&str]) {
        let sums: String = files
            .iter()
            .map(|name| {
                put(dir, name, "new");
                format!("{}  {name}\n", net::hex(&Sha256::digest(b"new")))
            })
            .collect();
        put(dir, "SHA256SUMS.txt", &sums);
    }

    #[test]
    fn an_upgrade_keeps_what_is_the_users() {
        let root = scratch("test-vise");
        let (from, bin) = (root.join("bundle"), root.join("bin"));
        bundle(
            &from,
            &[
                "xinput1_4.dll",
                "vise_core.dll",
                "vise.ini",
                "plugins/vise-mnk.asi",
                "plugins/vise-menu.asi",
                "scripts/lib/a.luau",
                "docs/x.md",
            ],
        );
        put(&bin, "vise_core.dll", "old");
        put(&bin, "xinput1_4.dll.off", "old");
        put(&bin, "vise.ini", "mine");
        put(&bin, "plugins/vise-mnk.asi.off", "old");
        put(&bin, "scripts/mine.luau", "mine");
        put(&bin, "scripts/lib/a.luau", "edited");
        install_bundle(&from, &bin).unwrap();
        let read = |name: &str| std::fs::read_to_string(bin.join(name)).unwrap_or_default();
        assert_eq!(read("vise.ini"), "mine");
        assert_eq!(read("scripts/mine.luau"), "mine");
        assert_eq!(read("scripts/lib/a.luau"), "new");
        assert_eq!(read("scripts/lib/a.luau.pre-vise.bak"), "edited");
        assert_eq!(read("xinput1_4.dll.off"), "new");
        assert_eq!(read("plugins/vise-mnk.asi.off"), "new");
        assert_eq!(read("plugins/vise-menu.asi"), "new");
        assert!(!bin.join("xinput1_4.dll").exists() && !bin.join("plugins/vise-mnk.asi").exists());
        assert!(!bin.join("docs").exists());
        assert_eq!(
            state(&bin),
            State::Installed {
                version: None,
                enabled: false
            }
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn scripts_are_listed_and_switched_by_renaming() {
        let root = scratch("test-vise-scripts");
        put(&root, "scripts/a.luau", "--!nonstrict\n-- does a thing\n-- more\ncode()\n");
        put(&root, "scripts/b.luau.off", "code()\n");
        put(&root, "scripts/notes.txt", "-- not a script\n");
        put(&root, "scripts/lib/c.luau", "-- library\n");
        put(&root, "scripts/examples/d.luau", "-- example\n");
        let list = scripts(&root);
        assert_eq!(
            list,
            [
                Script { name: "a".into(), enabled: true, about: "does a thing".into() },
                Script { name: "b".into(), enabled: false, about: String::new() },
            ]
        );
        set_script(&root, "a", false).unwrap();
        set_script(&root, "b", true).unwrap();
        let on = |n: &str| root.join("scripts").join(n).exists();
        assert!(on("a.luau.off") && !on("a.luau") && on("b.luau") && !on("b.luau.off"));
        // contents kept, lib and examples untouched, no clobbering, no escaping
        assert_eq!(std::fs::read_to_string(root.join("scripts/a.luau.off")).unwrap().lines().count(), 4);
        assert!(on("lib/c.luau") && on("examples/d.luau"));
        put(&root, "scripts/a.luau", "new");
        assert!(set_script(&root, "a", true).is_err());
        assert!(set_script(&root, "../x", true).is_err() && set_script(&root, "lib/c", false).is_err());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_tampered_or_escaping_bundle_is_refused_and_a_foreign_proxy_kept() {
        let root = scratch("test-vise-bad");
        let (from, bin) = (root.join("bundle"), root.join("bin"));
        bundle(&from, &["xinput1_4.dll", "vise_core.dll"]);
        put(&from, "vise_core.dll", "tampered");
        put(&bin, "xinput1_4.dll", "someone else's");
        assert!(install_bundle(&from, &bin).is_err());
        put(&from, "SHA256SUMS.txt", "00  ../escape\n");
        assert!(install_bundle(&from, &bin).is_err());
        bundle(&from, &["xinput1_4.dll", "vise_core.dll"]);
        install_bundle(&from, &bin).unwrap();
        assert_eq!(
            std::fs::read_to_string(bin.join("xinput1_4.dll.pre-vise.bak")).unwrap(),
            "someone else's"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Installs the real newest bundle into a pretend LARP `bin/` under
    /// `scratch/`. `cargo test -- --ignored`
    #[test]
    #[ignore = "network"]
    fn the_real_bundle_installs() {
        let root = scratch("live-vise");
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let releases = releases().unwrap();
        let latest = releases.iter().find(|a| !a.prerelease).unwrap();
        // `install` refuses while a game runs, so its steps are run one by one
        let zip = root.join(&latest.name);
        net::download(latest, &zip, &mut |_| {}).unwrap();
        net::unzip(&zip, &root.join("unpacked")).unwrap();
        install_bundle(
            &root
                .join("unpacked")
                .join(latest.name.trim_end_matches(".zip")),
            &bin,
        )
        .unwrap();
        let state = state(&bin);
        println!("{} -> {state:?}", latest.name);
        assert!(matches!(
            state,
            State::Installed {
                enabled: true,
                version: Some(_)
            }
        ));
    }
}
