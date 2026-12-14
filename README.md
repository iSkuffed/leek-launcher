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
- **Play**: runs LARP's `linux/run.sh` and keeps its output in a log.

LARP is the only runtime so far. Vodka is listed as coming soon.

## Running it

You need Proton and `umu-launcher` for LARP itself.

    cargo build --release
    ./target/release/leek-launcher

Keys: 1–4 pages, ↑ ↓ rows, ← → values, Q/E tabs, Enter. No gamepad input yet.

The launcher keeps `config.toml` in `~/.config/leek-launcher/`, its logs in
`~/.local/state/leek-launcher/` and downloads in
`~/.local/share/leek-launcher/`.

## Developing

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

## Credits and licence

GPL-3.0-or-later. LARP is by CyberLeek and the LarpCity contributors. VISE is by
letilav0 (MIT). Headings are set in Bebas Neue (SIL OFL, `assets/fonts/`). The
backdrop was generated with ChatGPT. The parody logo
(`assets/game-logo.png`) is the author's own art.
