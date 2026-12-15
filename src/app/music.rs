//! Optional launcher music, downloaded once and played while the game is closed.

use super::{App, Done};
use anyhow::{Context as _, Result, ensure};
use eframe::egui;
use launcher::{ID, config, net};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

const VOLUME: f32 = 0.12;
const MANIFEST_URL: &str = include_str!("../../packaging/music-manifest-url.txt");

pub(super) struct Music {
    manifest: Option<String>,
    track: Track,
    playback: Option<Playback>,
}

enum Track {
    Idle,
    Loading,
    Ready(PathBuf),
    Unavailable,
    Failed(String),
}

impl Music {
    pub(super) fn new() -> Self {
        let manifest = std::env::var("LEEK_LAUNCHER_MUSIC_MANIFEST_URL")
            .ok()
            .or_else(|| {
                MANIFEST_URL
                    .lines()
                    .map(str::trim)
                    .find(|line| !line.is_empty() && !line.starts_with('#'))
                    .map(str::to_owned)
            })
            .filter(|url| !url.is_empty());
        Self {
            manifest,
            track: Track::Idle,
            playback: None,
        }
    }

    pub(super) fn stop(&mut self) {
        self.playback = None;
    }

    pub(super) fn fetched(&mut self, result: Result<Option<PathBuf>, String>) {
        self.track = match result {
            Ok(Some(path)) => Track::Ready(path),
            Ok(None) => Track::Unavailable,
            Err(error) => Track::Failed(error),
        };
    }
}

impl App {
    pub(super) fn update_music(&mut self) {
        if self.game_running() || !self.config.launcher_music.unwrap_or(true) {
            self.music.stop();
            return;
        }
        match &self.music.track {
            Track::Idle => {
                if let Some(manifest) = self.music.manifest.clone() {
                    self.music.track = Track::Loading;
                    let folder = config::xdg("XDG_CACHE_HOME", ".cache")
                        .join(ID)
                        .join("music");
                    self.background(move || {
                        Done::Music(
                            prepare(&manifest, &folder).map_err(|error| format!("{error:#}")),
                        )
                    });
                }
            }
            Track::Ready(path) if self.music.playback.is_none() => match Playback::start(path) {
                Ok(playback) => self.music.playback = Some(playback),
                Err(error) => self.music.track = Track::Failed(format!("{error:#}")),
            },
            _ => {}
        }
    }

    pub(super) fn music_control(&mut self, ui: &mut egui::Ui) {
        if self.music.manifest.is_none() {
            return;
        }
        let on = self.config.launcher_music.unwrap_or(true);
        let label = if on {
            "Launcher Music: On"
        } else {
            "Launcher Music: Off"
        };
        let help = if on {
            match &self.music.track {
                Track::Loading => "Downloading launcher music in the background.",
                Track::Unavailable => "The music source currently has no track.",
                Track::Failed(error) => error,
                _ => "Plays quietly until the game starts. The initial setting is On.",
            }
        } else {
            "Turn on quiet background music in the launcher. The initial setting is On."
        };
        // Turning On also restores the initial setting, and retries a failed download.
        if ui.button(label).on_hover_text(help).clicked() {
            self.config.launcher_music = on.then_some(false);
            if on {
                self.music.stop();
            } else if matches!(self.music.track, Track::Unavailable | Track::Failed(_)) {
                self.music.track = Track::Idle;
            }
            self.save_config();
        }
    }
}

struct Playback {
    _player: Player,
    _device: MixerDeviceSink,
}

impl Playback {
    fn start(path: &Path) -> Result<Self> {
        let source = Decoder::new_looped(BufReader::new(File::open(path)?))
            .context("Could not read launcher music as Ogg Vorbis")?;
        let mut device = DeviceSinkBuilder::open_default_sink()
            .context("Could not open the default audio output for launcher music")?;
        device.log_on_drop(false);
        let player = Player::connect_new(device.mixer());
        player.set_volume(VOLUME);
        player.append(source);
        Ok(Self {
            _player: player,
            _device: device,
        })
    }
}

#[derive(Deserialize)]
struct Manifest {
    track: Option<Download>,
}

#[derive(Deserialize)]
struct Download {
    url: String,
    sha256: String,
}

fn prepare(manifest: &str, cache: &Path) -> Result<Option<PathBuf>> {
    ensure!(
        manifest.starts_with("https://"),
        "The music manifest must use HTTPS"
    );
    let key = net::hex(&Sha256::digest(manifest.as_bytes()));
    let path = cache.join(format!("{key}.ogg"));
    if path.is_file() {
        return Ok(Some(path));
    }

    let json = fetch(manifest, 8 * 1024).context("Could not download the music manifest")?;
    let manifest: Manifest =
        serde_json::from_slice(&json).context("Could not read the music manifest")?;
    let Some(track) = manifest.track else {
        return Ok(None);
    };
    ensure!(
        track.sha256.len() == 64 && track.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
        "The music manifest must give a SHA-256 checksum"
    );
    let bytes = fetch(&track.url, 16 * 1024 * 1024).context("Could not download launcher music")?;
    ensure!(
        net::hex(&Sha256::digest(&bytes)).eq_ignore_ascii_case(&track.sha256),
        "Launcher music did not match its checksum"
    );

    fs::create_dir_all(cache)?;
    let mut file = tempfile::NamedTempFile::new_in(cache)?;
    file.write_all(&bytes)?;
    let mut source = Decoder::try_from(File::open(file.path())?)
        .context("Launcher music must be an Ogg Vorbis audio file")?;
    ensure!(source.next().is_some(), "Launcher music is empty");
    file.persist(&path).map_err(|error| error.error)?;
    Ok(Some(path))
}

fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    // The shared HTTPS-only agent also rejects redirects to HTTP.
    Ok(net::agent()
        .get(url)
        .config()
        .timeout_global(Some(Duration::from_secs(25)))
        .build()
        .call()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?)
}
