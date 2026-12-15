//! Optional launcher music, downloaded once and played while the game is closed.

use super::{App, Done, chrome};
use crate::style::{self, Icon};
use anyhow::{Context as _, Result, ensure};
use eframe::egui::{self, Align2, Color32, Rect, Sense, pos2, vec2};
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

const DEFAULT_VOLUME: u8 = 12;
const MUTE: &str = "music-mute";
const VOLUME: &str = "music-volume";
/// How much the bar adds to the left of the speaker when open.
const BAR_WIDTH: f32 = 170.0;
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

    pub(super) fn has_focus(&self, ctx: &egui::Context) -> bool {
        let ids = [egui::Id::new(MUTE), egui::Id::new(VOLUME)];
        ctx.memory(|memory| memory.focused().is_some_and(|id| ids.contains(&id)))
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
            Track::Ready(path) if self.music.playback.is_none() => {
                match Playback::start(path, self.music_volume()) {
                    Ok(playback) => self.music.playback = Some(playback),
                    Err(error) => self.music.track = Track::Failed(format!("{error:#}")),
                }
            }
            _ => {}
        }
    }

    fn music_volume(&self) -> u8 {
        self.config
            .launcher_music_volume
            .unwrap_or(DEFAULT_VOLUME)
            .min(100)
    }

    /// The speaker left of the window buttons. Pointing at it opens the
    /// volume bar to its left; pressing it mutes.
    pub(super) fn music_control(&mut self, ctx: &egui::Context) {
        if self.music.manifest.is_none() {
            return;
        }
        let on = self.config.launcher_music.unwrap_or(true);
        let right = ctx.content_rect().right() - 2.0 * chrome::BUTTON.x;
        let top = ctx.content_rect().top() + chrome::HEADROOM;
        let span = |t: f32| {
            let width = chrome::BUTTON.x + BAR_WIDTH * t;
            Rect::from_min_size(pos2(right - width, top), vec2(width, chrome::BAR))
        };
        // open while pointed at, dragged, or holding the keyboard focus
        let id = egui::Id::new("music-open");
        let was = ctx.data(|d| d.get_temp::<f32>(id)).unwrap_or(0.0);
        let open = ctx
            .input(|i| i.pointer.hover_pos())
            .is_some_and(|p| span(was).contains(p))
            || ctx.dragged_id() == Some(egui::Id::new(VOLUME))
            || self.music.has_focus(ctx);
        let t = ctx.animate_bool_with_time(id.with("t"), open, 0.12);
        ctx.data_mut(|d| d.insert_temp(id, t));

        let previous = self.music_volume();
        let mut volume = previous;
        let mut unmute = false;
        let mut toggle = false;
        egui::Area::new(egui::Id::new("music"))
            .order(egui::Order::Foreground)
            .fixed_pos(span(t).min)
            .constrain(false)
            .show(ctx, |ui| {
                let (all, _) = ui.allocate_exact_size(span(t).size(), Sense::hover());
                let painter = ui.painter().with_clip_rect(all);
                if t > 0.0 {
                    painter.rect_filled(
                        all,
                        chrome::BAR / 2.0,
                        style::PLUM.gamma_multiply(0.92 * t),
                    );
                }

                let speaker = Rect::from_min_max(pos2(right - chrome::BUTTON.x, top), all.max);
                let mute = ui.interact(speaker, egui::Id::new(MUTE), Sense::click());
                if mute.hovered() || mute.has_focus() {
                    painter.circle_filled(speaker.center(), 14.0, Color32::from_white_alpha(28));
                }
                let mark = if on { Icon::Speaker } else { Icon::Muted };
                style::icon(&painter, mark, speaker.center(), 22.0, style::TEXT);
                let help = match &self.music.track {
                    _ if !on => "Unmute launcher music",
                    Track::Loading => "Downloading launcher music in the background",
                    Track::Unavailable => "The music source currently has no track",
                    Track::Failed(error) => error,
                    _ => "Mute launcher music",
                };
                mute.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, help)
                });
                toggle = mute.on_hover_text(help).clicked();

                if t == 0.0 {
                    return;
                }
                // placed from the speaker, so the bar slides out from it
                let y = speaker.center().y;
                let track = Rect::from_min_max(
                    pos2(speaker.left() - 112.0, y - 2.0),
                    pos2(speaker.left() - 8.0, y + 2.0),
                );
                let hit = track.expand2(vec2(7.0, 12.0));
                let slider = ui.interact(hit, egui::Id::new(VOLUME), Sense::click_and_drag());
                if slider.double_clicked() {
                    volume = DEFAULT_VOLUME;
                    unmute = true;
                } else if (slider.clicked() || slider.dragged())
                    && let Some(at) = slider.interact_pointer_pos()
                {
                    let share = ((at.x - track.left()) / track.width()).clamp(0.0, 1.0);
                    volume = (share * 100.0).round() as u8;
                    unmute = true;
                }
                if slider.has_focus() {
                    ui.memory_mut(|m| {
                        let arrows = egui::EventFilter {
                            horizontal_arrows: true,
                            ..Default::default()
                        };
                        m.set_focus_lock_filter(slider.id, arrows);
                    });
                    ui.input(|i| {
                        let step = i32::from(i.key_pressed(egui::Key::ArrowRight))
                            - i32::from(i.key_pressed(egui::Key::ArrowLeft));
                        if step != 0 {
                            volume = (i32::from(volume) + step).clamp(0, 100) as u8;
                            unmute = true;
                        }
                        if i.key_pressed(egui::Key::Delete) {
                            volume = DEFAULT_VOLUME;
                        }
                    });
                }

                let knob = pos2(track.left() + track.width() * f32::from(volume) / 100.0, y);
                let fill = if on || unmute {
                    style::PINK
                } else {
                    Color32::from_white_alpha(90)
                };
                painter.rect_filled(track, 2.0, Color32::from_white_alpha(45));
                painter.rect_filled(track.with_max_x(knob.x), 2.0, fill);
                let big = slider.hovered() || slider.dragged() || slider.has_focus();
                painter.circle_filled(knob, if big { 7.0 } else { 6.0 }, style::TEXT);
                painter.text(
                    pos2(track.left() - 28.0, y + 1.0),
                    Align2::CENTER_CENTER,
                    format!("{volume}%"),
                    style::head(19.0),
                    if on || unmute {
                        style::TEXT
                    } else {
                        style::DIM
                    },
                );
                slider.widget_info(|| {
                    egui::WidgetInfo::slider(true, f64::from(volume), "Music Volume")
                });
                // out of the way while the bar is moved
                if !slider.dragged() {
                    slider.on_hover_text(format!(
                        "Music Volume (default {DEFAULT_VOLUME}%). Double-click to reset."
                    ));
                }
            });

        // moving the bar while muted turns the music back on
        let unmute = unmute && !on;
        if toggle || unmute {
            let now = unmute || !on;
            self.config.launcher_music = (!now).then_some(false);
            if !now {
                self.music.stop();
            } else if matches!(self.music.track, Track::Unavailable | Track::Failed(_)) {
                self.music.track = Track::Idle;
            }
        }
        if volume != previous {
            self.config.launcher_music_volume = (volume != DEFAULT_VOLUME).then_some(volume);
            if let Some(playback) = &self.music.playback {
                playback.set_volume(volume);
            }
        }
        if toggle || unmute || volume != previous {
            self.save_config();
        }
    }
}

struct Playback {
    player: Player,
    _device: MixerDeviceSink,
}

impl Playback {
    fn start(path: &Path, volume: u8) -> Result<Self> {
        let source = Decoder::new_looped(BufReader::new(File::open(path)?))
            .context("Could not read launcher music as Ogg Vorbis")?;
        let mut device = DeviceSinkBuilder::open_default_sink()
            .context("Could not open the default audio output for launcher music")?;
        device.log_on_drop(false);
        let playback = Self {
            player: Player::connect_new(device.mixer()),
            _device: device,
        };
        playback.set_volume(volume);
        playback.player.append(source);
        Ok(playback)
    }

    fn set_volume(&self, volume: u8) {
        self.player.set_volume(f32::from(volume) / 100.0);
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
