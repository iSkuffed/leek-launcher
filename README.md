# Leek Launcher

An unofficial GTA VI PC launcher for Linux, so that nobody has to edit `.txt` or
`.ini` files to play. Not affiliated with Rockstar or any runtime project.

It needs your own copy of the game. It downloads no game files and changes none.

## What it does

- **Install**: uses a LARP folder you already have, or downloads a release from
  `larpcity/larp` (latest or pre-release), checked against GitHub's SHA-256.
  Runs LARP's first-time setup. Installs, updates and switches off
  [VISE](https://github.com/letilav0/VISE).
- **Game Settings**: built from LARP's own `settings.ini`, comments and all. A
  change rewrites only that value. LARP reads the file at start, so changes
  apply on the next launch.
- **Launch Options**: frame generation, upscaler, DLSS preset, Reflex, frame
  cap, set as environment variables on the game. `linux.env` is never written.
- **Play**: runs LARP's `linux/run.sh` and keeps its output in a log. Shows the
  notes of LARP's newest release.
- **Run History**: every run's length, result, frame rates and settings, read
  from that log, with any two side by side and a graph of the frame rates.
  `leek-launcher --import-logs <folder>` adds saved game logs to it.

**Vodka** (experimental on Linux) can be picked in the sidebar instead: the
launcher downloads `skuza-oss/vodka` and keeps its saves, settings and Proton
prefix in `~/.local/share/leek-launcher/vodka-data/`, so a Vodka set up by hand
is not written to. It has no VISE or Controls page yet.

## Running it

You need Proton and `umu-launcher` for LARP itself.

    cargo build --release
    ./target/release/leek-launcher

Keys: 1–6 pages, ↑ ↓ rows, ← → values, Q/E tabs, Enter. No gamepad input yet.

The launcher keeps `config.toml` in `~/.config/leek-launcher/`, its logs in
`~/.local/state/leek-launcher/` and downloads in
`~/.local/share/leek-launcher/`.

## Launcher Music

To publish a build with background music, upload an Ogg Vorbis file to a host
that serves the file directly over HTTPS. Run `sha256sum` on the Ogg file and
put the checksum and the audio URL in a text file named `music.json`. This
file is the manifest. It tells the launcher what to download and verify.

```json
{
  "track": {
    "url": "https://media.example.com/launcher-music.ogg",
    "sha256": "paste-the-64-character-checksum-here"
  }
}
```

Upload `music.json` too, then put its public HTTPS URL on its own line in
[`packaging/music-manifest-url.txt`](packaging/music-manifest-url.txt) before
building. To try a URL before packaging, set `LEEK_LAUNCHER_MUSIC_MANIFEST_URL`
when running the launcher. This overrides the URL built into the release.

LeekLauncher downloads and checks the track in the background, then caches
it for offline use. The speaker beside the window buttons mutes playback;
point at it to open the volume bar. Both settings are saved. The initial volume
is 12%, which a double-click on the bar (or Delete while it has the keyboard
focus) restores. The loop stops when the game starts and resumes
when the game closes.
Keeping the manifest URL fixed lets you change the audio URL for future
downloads, or publish `{"track": null}` to stop offering the download.
Installations that already have the cached track can keep playing it offline.

## Developing

Source builds also need the ALSA development package (`libasound2-dev` on
Debian or Ubuntu, `alsa-lib-devel` on Fedora).

    cargo test                  # offline
    cargo test -- --ignored     # asks GitHub, downloads ~170 MB into scratch/

    # never touches your real config or LARP data
    mkdir -p scratch/data/data/TITLE && cp tests/fixtures/settings.ini scratch/data/data/TITLE/
    cargo run -- --config-dir scratch/config --data-dir scratch/data --page settings

    # a picture of the window
    EFRAME_SCREENSHOT_TO=scratch/window.png cargo run --features screenshot

Code for one runtime lives in `src/runtime/<name>/`; `src/runtime/mod.rs` is
where the launcher picks between them.

## Releases and self-update

The launcher checks the latest release of `iSkuffed/leek-launcher`; with none it
reports that it is up to date. To replace itself it must run as an AppImage and
the release must hold:

- `leek-launcher-<version>-x86_64.AppImage`
- `SHA256SUMS` listing it
- `SHA256SUMS.minisig`, signed with the key matching `PUBLIC_KEY` in
  `src/update.rs`

## Packaging

    ./packaging/build-appimage.sh   # needs podman
    ./packaging/build-flatpak.sh    # needs flatpak and flatpak-builder

Both put their file in `dist/`. Build folders go in `target/packaging/`, or in
`$LEEK_PACKAGE_DIR` when that is set.

- The **AppImage** is built on Ubuntu 22.04, so it runs where glibc is 2.35 or
  newer. It updates itself when its folder can be written to.
- The **Flatpak** runs the game's scripts on the host (`flatpak-spawn --host`,
  see `src/host.rs`), so Proton and `umu-launcher` are the host's. It shares
  `~/.config/leek-launcher/` with the other builds, can see the whole file
  system, and leaves updating to Flatpak.

## Windows

    ISCC=path/to/ISCC.exe ./packaging/build-windows.sh   # needs cargo-xwin, zip, Inno Setup 6 or newer

It puts the installer, a zip for the self-updater and `SHA256SUMS-windows` in
`dist/`. The installer installs for the current user only. On Windows the
launcher starts LARP's `bin\launch.ps1`: launch options go into the `user.env`
in LARP's folder, between two comment lines, and the game's folder into
`game-dir.txt`. Vodka, Proton and the other Linux settings are not shown.

To update itself there, a release must also hold
`leek-launcher-<version>-windows-x86_64.zip`, `SHA256SUMS-windows` and
`SHA256SUMS-windows.minisig`.

## Credits and licence

GPL-3.0-or-later. LARP is by the LARP Team. VISE is by
letilav0 (MIT). Headings are set in Bebas Neue (SIL OFL, `assets/fonts/`). The
backdrop was generated with ChatGPT. The parody logo
(`assets/game-logo.png`) is the author's own art.
