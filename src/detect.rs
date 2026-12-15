//! Looking for what the player already has: a shallow walk through the places
//! people keep downloads and games. Never the whole disk.

use std::path::{Path, PathBuf};

/// Under the home folder.
const PLACES: [&str; 6] = [
    "Downloads",
    "Games",
    "Desktop",
    "Applications",
    ".local/share",
    "opt",
];

/// Calls `found` on `dir` and on the folders below it, `depth` levels down. A
/// folder it answers true for is not entered. Symlinked folders are not followed.
pub fn walk(dir: &Path, depth: usize, found: &mut dyn FnMut(&Path) -> bool) {
    if found(dir) || depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            walk(&entry.path(), depth - 1, found);
        }
    }
}

/// The home folder and the usual places, each with how deep to look in it.
pub fn places(home: &Path, in_home: usize, in_places: usize) -> Vec<(PathBuf, usize)> {
    let mut all = vec![(home.to_owned(), in_home)];
    all.extend(PLACES.iter().map(|p| (home.join(p), in_places)));
    if cfg!(windows) {
        all.push((home.join("Documents"), in_places));
        all.extend([r"C:\Games", r"D:\Games"].map(|p| (p.into(), in_places)));
    }
    all
}
