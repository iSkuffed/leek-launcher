# Leek Launcher: Unofficial GTA VI PC Launcher For Linux And Windows

Leek Launcher is a free, open-source (GPL-3.0) **GTA VI PC launcher for Linux and
Windows** with game-style menus, so nobody has to edit `.txt` or `.ini` files to
play. It sets up and starts the community GTA VI PC runtimes
**LARP (LarpCity)** and **Vodka**, and lets you change upscaler (DLSS, FSR, XeSS),
frame generation, frame cap, Proton version and every game setting from one window.

It needs your own copy of the game. It downloads no game files and changes none.
Not affiliated with Rockstar, Take-Two or any runtime project.

**[Website and screenshots](https://leek-launcher.leeklauncher.workers.dev/)** ·
**[Download](https://leek-launcher.leeklauncher.workers.dev/#downloads)**

> **Vodka has been discontinued.** Its developer, SKUZA, announced on December 24,
> 2026 that they are no longer developing, maintaining or distributing it, two days
> after GitHub blocked its repository over a DMCA notice from Take-Two. Leek Launcher
> still supports Vodka: if you already have it, choose its folder on the Install page.
> New download pages that use the Vodka name are not from SKUZA.
>
> GitHub has blocked `larpcity/larp` too, so the launcher cannot download either
> runtime at the moment. Folders you already have can still be used.

| Platform | Download | Status |
|---|---|---|
| Linux | AppImage or Flatpak from the [website](https://leek-launcher.leeklauncher.workers.dev/#downloads) | Stable |
| Windows, 64-bit | The installer from the [website](https://leek-launcher.leeklauncher.workers.dev/#downloads) | **Beta: needs testers.** It installs and opens, but few people have tried it. If you have Windows, please install it and [report what breaks](https://github.com/iSkuffed/leek-launcher/issues). |

## Questions

**Is there a launcher for GTA VI on PC?** Rockstar has not released a PC version.
Leek Launcher is for the community runtimes that run the console build on PC
(LARP and Vodka), using a copy of the game you own.

**Which runtimes does it support?** LARP (LarpCity) and Vodka (Linux).
You pick the one to use in the sidebar. Vodka has been discontinued by its
developer but still works with the launcher. GitHub has blocked both
repositories, so for now you need a folder you already have.

**Does it work on Linux?** Yes. It is an AppImage or a Flatpak. You also need
Proton and `umu-launcher`, which runs Proton outside Steam.

**Does it work on Windows?** There is a beta installer. It needs testers.

**Can I change settings without editing files?** That is what it is for: Game
Settings come from LARP's own `settings.ini` with its comments as explanations,
and Launch Options (upscaler, frame generation, DLSS preset, Reflex, frame cap,
Proton version) are plain words and toggles.

**Which port builds are worth trying?** The Scoreboard page lists the GTA VI
port builds and news from [PortWatch VI](https://portwatch.online/) and a second
ranking from [BuildWatch VI](https://buildwatch.online/), each read once an
hour, so you never need to open the sites. They score builds differently, so
the two lists are shown apart and never mixed.

**Does it send anything about me?** Only if you say Yes, once, and never
without that. After your first run of a minute or more the launcher asks
whether to share anonymous run reports; No is final and you are not asked
again. You can change your answer any time under Install, Launcher Settings, Share
Anonymous Run Reports, and Show Exactly What Would Be Sent there shows the real report.
Everything it sends is listed under [Run reports](#run-reports).

**Does it show how other players' runs went?** Yes: the Community Results tab
on the Scoreboard page. It lists runs that players of Leek Launcher chose to
share, per runtime and graphics card family, once at least 5 runs agree.
Beside them are ViceBoard's, BuildWatch's and PortWatch's own public numbers,
credited to each and kept apart, since each scores differently.

## What it does

- **Install**: uses a LARP folder you already have, or downloads a release from
  `larpcity/larp` (latest or pre-release), checked against GitHub's SHA-256, when
  GitHub offers it (it is blocked at the moment, see above).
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
- **Scoreboard**: PortWatch VI's ranking of GTA VI port builds (progress,
  frame rate, testers, status) and its news log, with a button to open each
  project's page. BuildWatch VI's own ranking (score, frame rate, verified or
  estimated) is a tab of its own. Each is read once an hour and kept for offline.
  The last tab, Community Results, shows what players of this launcher shared
  (see below) and, in sections of their own, ViceBoard's, BuildWatch's and
  PortWatch's numbers. If the shared results say one runtime clearly does better
  on your graphics card, the Play page shows a quiet line saying which, with the
  numbers it rests on; otherwise it shows nothing.
- **Launcher Music**: if the release includes a background track, it plays while
  the launcher is open. It stops while a game runs and resumes when the game
  closes. The speaker beside the window buttons mutes it; click the speaker to
  open the volume bar. The starting volume is 12%, and a double-click on the bar
  (or Delete while the bar has keyboard focus) sets it back. Both settings are
  saved. The track downloads in the background and is kept for offline use.

**Vodka** (Linux) can be picked in the sidebar instead: the
launcher uses the Vodka folder you choose and keeps its saves, settings and Proton
prefix in `~/.local/share/leek-launcher/vodka-data/`, so a Vodka set up by hand
is not written to. It has no VISE.

## Run reports

Off until you answer. The launcher asks once, after your first run of a minute
or more, and the answer is kept in `config.toml` (`share_reports`). Yes sends
the report you were shown, and one small report when each later run ends. No
sends nothing, ever, and is not asked again. Install > Launcher Settings > Share
Anonymous Run Reports changes it, and Install > Launcher Settings >
Show Exactly What Would Be Sent shows the real report of your latest run (or a
sample read from your PC if there is none yet), made by the same code that sends
it.

A report is one JSON message with exactly these fields:

    v (always 1), runtime (larp or vodka), runtime_version,
    os (the system's own name, such as "Fedora Linux 44 (Workstation Edition)"),
    gpu, driver, cpu (the models), ram_gb (whole gigabytes),
    proton (Linux only, the Proton build's name, or null),
    upscaler, frame_generator (what the run used, or null),
    fps_avg, fps_low (average and slowest 1% in gameplay, or null),
    minutes, outcome (clean, crashed, did_not_start or stopped)

A value the launcher does not know is `null`, never an empty text. Not sent:
your name, game or folder paths, any account, and any ID, serial number or
random number that could tell one PC or one person from another. The collector
adds only the date, and keeps no IP address. Runs under a minute are not
reported, a report is sent once and dropped if it does not arrive, and nothing
is queued or kept for later. The launcher sends it to
`https://leek-reports.leeklauncher.workers.dev/v1/report`, a small Cloudflare
Worker whose source is in `reports/`; it lists a runtime on a graphics card
family publicly only once 5 or more runs agree. The launcher reads the public
results from `/v1/aggregates.json` on the same host, once an hour at most, when
you open Community Results (and at start, if you answered Yes).

## Running it

You need Proton and `umu-launcher` for LARP itself.

    cargo build --release
    ./target/release/leek-launcher

Keys: 1–7 pages, ↑ ↓ rows, ← → values, Q/E tabs, Enter. A gamepad works too.

The launcher keeps `config.toml` in `~/.config/leek-launcher/`, its logs in
`~/.local/state/leek-launcher/` and downloads in
`~/.local/share/leek-launcher/`.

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

The launcher reads `https://leek-launcher.leeklauncher.workers.dev/latest.json`,
which names the newest version, its files and the page to get it from. The site,
that file and the downloads are published together, so the source can move
without leaving anyone behind:

    ./packaging/publish-site.sh          # builds dist/site and deploys it (Cloudflare Workers)
    ./packaging/publish-site.sh --check  # builds and checks it only

Versions 0.9.1 and older read GitHub's latest release of `iSkuffed/leek-launcher`
instead, so that one has to hold the same files, Windows ones included.

Press Install on the update notice and the launcher installs the new version
itself, after checking its signature. The AppImage and the Windows version swap
their own file. The .deb, .rpm and Flatpak install the new package (from
0.9.3 on), and the system may ask for a password. A build folder, and
the .rpm on an image-based system such as Bazzite, only link to the download
page. For all of them a release must hold:

- `leek-launcher-<version>-x86_64.AppImage`, `.deb`, `.rpm` and `.flatpak`
- `SHA256SUMS` listing them, so that one signature covers every Linux download
- `SHA256SUMS.minisig`, signed with the key matching `PUBLIC_KEY` in
  `src/update.rs`

## Packaging

    ./packaging/build-appimage.sh   # needs podman
    ./packaging/build-deb-rpm.sh    # needs podman
    ./packaging/build-flatpak.sh    # needs flatpak and flatpak-builder

Each puts its files in `dist/`. Build folders go in `target/packaging/`, or in
`$LEEK_PACKAGE_DIR` when that is set.

- The **AppImage** is built on Ubuntu 22.04, so it runs where glibc is 2.35 or
  newer. It updates itself when its folder can be written to.
- The **.deb** and **.rpm** are built in the same Ubuntu 22.04 container (with
  [nfpm](https://nfpm.goreleaser.com/)), so they run on Ubuntu 22.04, Debian 12,
  Fedora and anything newer. The binary is a second build of the AppImage's:
  `LEEK_LAUNCHER_PACKAGED` makes the launcher update by installing the new package
  instead of swapping its own file. They need ALSA, and recommend `umu-launcher`
  (Proton is the user's). Install them from a terminal:

      sudo apt install ./leek-launcher-<version>-x86_64.deb
      sudo dnf install ./leek-launcher-<version>-x86_64.rpm

  GNOME Software and KDE Discover ask for a password to install a local,
  unsigned `.rpm` and can look as if nothing happened, so use the command.
  The packages are not signed by a package key; `SHA256SUMS` and its minisign
  signature are how a download is checked.
- The **Flatpak** runs the game's scripts on the host (`flatpak-spawn --host`,
  see `src/host.rs`), so Proton and `umu-launcher` are the host's. It shares
  `~/.config/leek-launcher/` with the other builds, can see the whole file
  system, and updates itself with `flatpak install` on the host.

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
