// no console window behind the app on Windows
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod style;

use anyhow::Context as _;
use eframe::egui;
use launcher::{ID, NAME, config::xdg, update};
use std::path::PathBuf;

fn usage() -> String {
    let data = if cfg!(windows) {
        "the one in LARP's folder"
    } else {
        "~/.local/share/larp"
    };
    format!(
        "{NAME}\n\n  --config-dir <dir>  keep the launcher's config and logs here\n  --data-dir <dir>    use this as LARP's data folder instead of {data}\n  --page <name>       open on play, settings, options, controls, install, history or portwatch\n  --print-launch      print what Play would run and its added environment, then exit
  --import-logs <dir>  add the saved game logs in this folder to Run History, then exit
  --prompts <mode>    show the hints for pad or keyboard, and ignore the pad (for screenshots)"
    )
}

/// What Play would run for the config in `dir`. Starts nothing.
fn print_launch(dir: &std::path::Path, data: Option<&std::path::Path>) -> anyhow::Result<()> {
    let (config, _) = launcher::config::load(dir);
    let entry = config.entry();
    let dir = entry.dir.as_deref().context("no runtime folder is set")?;
    let exe = config.game_exe.as_deref().context("no game is set")?;
    let plan = config.runtime.plan(dir, exe, entry, data)?;
    print!(
        "{}{} {}",
        if plan.gamemode { "gamemoderun " } else { "" },
        launcher::game::SHELL,
        plan.script.display()
    );
    for arg in &plan.args {
        print!(" {}", arg.display());
    }
    match &plan.crash_log {
        Some(log) => println!("\nstderr kept in {} (the last one as .1)", log.display()),
        None => println!("\nstderr goes to the launcher's log"),
    }
    println!("added to the environment:");
    for (name, value) in &plan.env {
        println!("  {name}={value}");
    }
    if !plan.overlay.is_empty() {
        println!("overrides the environment for this launch:");
        for (name, value) in &plan.overlay {
            println!("  {name}={value}");
        }
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    // glibc keeps big freed buffers (decoded pictures) for itself unless they
    // are mapped on their own, which hands them back when freed
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: sets an allocator number, before any thread starts
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
    let mut options = app::Options::default();
    let mut import_logs = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .map(PathBuf::from)
                .ok_or_else(|| anyhow::anyhow!("{} needs a value", arg.to_string_lossy()))
        };
        match arg.to_str() {
            Some("--config-dir") => options.config_dir = Some(value()?),
            Some("--data-dir") => options.data_dir = Some(std::path::absolute(value()?)?),
            Some("--prompts") => {
                options.prompts = Some(match value()?.to_str() {
                    Some("pad") => app::pad::Mode::Pad,
                    Some("keyboard") => app::pad::Mode::Keyboard,
                    _ => anyhow::bail!("--prompts is pad or keyboard"),
                })
            }
            Some("--print-launch") => options.print_launch = true,
            Some("--import-logs") => import_logs = Some(value()?),
            Some("--page") => options.page = value()?.to_string_lossy().into_owned(),
            Some("-h" | "--help") => {
                println!("{}", usage());
                return Ok(());
            }
            _ => anyhow::bail!("unknown argument\n{}", usage()),
        }
    }
    // the config and logs stay together when a folder is given for them
    let config_dir = options.config_dir.clone();
    let paths = app::Paths {
        config: config_dir
            .clone()
            .unwrap_or_else(|| xdg("XDG_CONFIG_HOME", ".config").join(ID)),
        state: config_dir.unwrap_or_else(|| xdg("XDG_STATE_HOME", ".local/state").join(ID)),
        share: xdg("XDG_DATA_HOME", ".local/share").join(ID),
    };

    if let Some(folder) = import_logs {
        let mut logs: Vec<PathBuf> = std::fs::read_dir(&folder)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<_>>()?;
        logs.retain(|path| path.extension().is_some_and(|e| e == "log"));
        logs.sort();
        let added = launcher::history::import(&paths.state, &logs)?;
        println!("{added} of {} logs added to Run History", logs.len());
        return Ok(());
    }
    if options.print_launch {
        return print_launch(&paths.config, options.data_dir.as_deref());
    }
    update::tidy();
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(app::chrome::DESIGN)
            // for the strip above the frame
            .with_transparent(true)
            .with_min_inner_size(app::chrome::MIN_SIZE)
            .with_decorations(false)
            .with_maximize_button(false)
            .with_icon(app::chrome::icon())
            // the desktop entry's name, which a Flatpak requires to be its id
            .with_app_id(std::env::var("FLATPAK_ID").unwrap_or_else(|_| ID.into())),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        NAME,
        native,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, paths, options)))),
    )
    .map_err(|e| anyhow::anyhow!("the window could not open: {e}"));
    // the Windows build has no console, so without this a failed start shows nothing at all
    #[cfg(windows)]
    if let Err(e) = &result {
        alert(&format!(
            "{NAME} could not open its window. Installing the newest driver for your graphics card usually fixes this.\n\nDetails: {e}"
        ));
    }
    // an update installed while it ran takes over now
    update::relaunch_if_asked();
    result
}

#[cfg(windows)]
fn alert(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide(NAME));
    // SAFETY: both strings end in a zero and live through the call
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_ICONERROR,
        )
    };
}
