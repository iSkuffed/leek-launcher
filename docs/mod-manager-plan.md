# Mod Manager Plan

Written 2026-12-15 from the ViceLauncher research (`~/tmp-overflow/agents/vice-mods-report.md`).

## What we already have

`src/runtime/larp/vise.rs` installs, updates and switches off VISE (a script extender), checks its bundle
against `vise-bundle.json` hashes, refuses escaping paths, keeps the user's own files on upgrade, and lists
Luau scripts in `bin/scripts` with an on/off switch done by renaming (`.luau.off`, `plugins/.disabled/`).
The mod manager is a catalogue plus an install engine on top of that, not a new system.

## What ViceLauncher does, and what we do better

| Topic | ViceLauncher | Leek Launcher |
|---|---|---|
| Catalogue | `portwatch-vi.xyz/data/mods.json`, no checksum, no download URL, no terms | Our own manifest with sha256, size, URL, version, licence |
| Download | "Latest release" of a repo, unpinned | Pinned asset, verified before anything is written |
| Unzip | Copies files, no path checks | Rejects `..`, absolute paths, symlinks, oversize archives |
| Conflicts | Skips files owned by another mod, silently overwrites unmanaged files | Never overwrites a file it does not own: stops and says which file |
| Remove | Deletes the manifest's files | Same, and checks each file still has the recorded hash |
| Off switch | Renames the whole `mods/` folder for one run | Per mod, plus one "Mods" on/off for troubleshooting |
| Native code | No warning | Plain warning before any `.asi` or `.so` install |

## Decisions needed before building

1. **Catalogue source.** Recommended: our own `mods.json` published from the GH Site (the same way the music manifest
   is served), so we control checksums and can drop a bad mod in minutes. Seed it from `dazacode/gta6-mods-catalog`
   (code MIT, data CC0, 183 usable entries with sha256, url, size) and filter to mods whose licence allows linking.
   Do not depend on PortWatch's catalogue: no checksums, no licence, no `robots.txt`. We could ask its maker later.
2. **Version 1 scope.** Recommended: VISE Luau scripts and VISE native plugins for LARP, installed from the mod's own
   GitHub release. Vodka and plain `.asi` or `.dll` mods follow once the engine is proven.
3. **Where it lives.** Recommended: a new "Mods" page in the sidebar (page 8, after Port Watch).

## Build order

1. `src/mods.rs`, the engine, with tests and no UI:
   - download to the launcher's state folder (never `/tmp`, which is memory on some systems), verify sha256 and size;
   - safe unzip into a staging folder, then route by kind: Luau script to `scripts/`, native plugin to `plugins/`,
     override to `mods/<mount>/`, nothing else;
   - manifest `mods/installed.json`: mod id, version, source URL, sha256, every file written with its own hash;
   - install refuses on conflict; update removes only files the old version wrote; remove checks hashes first;
   - disabled state reuses VISE's rename convention.
   Tests: path escape, symlink, wrong hash, conflict with another mod, conflict with a user file, update that drops a
   file, remove that leaves a user-edited file, interrupted download.
2. Catalogue fetch: `mods.json` read hourly and cached for offline, failing on its own like the Port Watch sources.
   A small script builds it from the dazacode catalogue and GitHub release digests, and is re-run when we add mods.
3. "Mods" page: rows of name, author, kind and status; the detail pane shows the description, version, licence, the
   source link, Install, Update, Remove and Off. Every marker has a tooltip (AGENTS.md rule 3):
   "Runs Native Code" for plugins, "Script" for Luau, "Update Available".
   The page asks to install VISE first when it is missing (one button, using the existing installer).
4. Trust and safety: a one-time plain notice that mods are made by other people and native ones run with the game's
   rights; a confirmation per native plugin showing author, licence and source; no auto-update without a click.
5. Run History records which mods were active, so a crash can be matched to a mod. Optional field in run reports
   only if the user already shares reports (it is not part of the current report schema).
6. README, GH Site and `llms.txt` get a Mods section once it works.

## Not in version 1

Nexus Mods, user-supplied zip files ("Add A Mod File"), shader replacement, INI tweaks, ReShade presets, tester
"works on" votes (the other site's votes can show `n = 1` as "works", so we would not trust them), and mirroring
mod archives ourselves (we link to upstream releases and respect licences).

## Risks to keep in view

- Native mods run in the game's process, and the loader is an `xinput1_4.dll` proxy that some anti-malware flags.
- A mod author can replace a release asset: pinned hashes mean the install fails instead of installing something new.
- Licences differ per mod; GPL mods need their source link, and `null` licence means all rights reserved.
- Anonymous GitHub API use is limited to 60 requests an hour, so the catalogue carries download URLs and we do not
  call the API per mod.
