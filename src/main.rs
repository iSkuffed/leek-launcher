mod app;
mod style;

use eframe::egui;
use launcher::{ID, NAME, config::xdg, update};
use std::path::PathBuf;

fn usage() -> String {
    format!(
        "{NAME}\n\n  --config-dir <dir>  keep the launcher's config and logs here\n  --data-dir <dir>    use this as LARP's data folder instead of ~/.local/share/larp\n  --page <name>       open on play, settings, options or install\n  --prompts <mode>    show the hints for pad or keyboard, and ignore the pad (for screenshots)"
    )
}

fn main() -> anyhow::Result<()> {
    let mut options = app::Options::default();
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

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size(app::chrome::MIN_SIZE)
            .with_decorations(false)
            .with_maximize_button(false)
            .with_icon(app::chrome::icon())
            .with_app_id(ID),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let result = eframe::run_native(
        NAME,
        native,
        Box::new(|cc| Ok(Box::new(app::App::new(cc, paths, options)))),
    )
    .map_err(|e| anyhow::anyhow!("the window could not open: {e}"));
    // an update installed while it ran takes over now
    update::relaunch_if_asked();
    result
}
