//! The launcher's own updates: the check on start and from the Install page,
//! and the small notice that offers a newer version (ported from Skratch; the
//! work itself is in `launcher::update`).

use super::App;
use crate::style;
use eframe::egui::{self, Frame, RichText};
use launcher::{
    NAME,
    update::{self, Msg, Release},
};
use std::sync::{
    Arc,
    mpsc::{self, Receiver, Sender},
};

pub(super) struct Updates {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    checking: bool,
    installing: bool,
    installed: bool,
    /// What the last check or install came to.
    pub(super) status: String,
    available: Option<Release>,
    /// The notice was put away; the next check brings it back.
    dismissed: bool,
}

impl Default for Updates {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            checking: false,
            installing: false,
            installed: false,
            status: String::new(),
            available: None,
            dismissed: false,
        }
    }
}

impl App {
    fn wake(&self) -> Arc<dyn Fn() + Send + Sync> {
        let ctx = self.ctx.clone();
        Arc::new(move || ctx.request_repaint())
    }

    pub(super) fn check_for_updates(&mut self) {
        let wake = self.wake();
        let updates = &mut self.updates;
        if updates.checking || updates.installing || updates.installed {
            return;
        }
        updates.checking = true;
        updates.dismissed = false;
        updates.status = "Checking…".into();
        update::check(updates.tx.clone(), wake);
    }

    pub(super) fn poll_updates(&mut self) {
        let updates = &mut self.updates;
        while let Ok(msg) = updates.rx.try_recv() {
            match msg {
                Msg::Available(release) => {
                    updates.checking = false;
                    updates.status = format!("{NAME} {} is out.", release.version);
                    updates.available = Some(release);
                }
                Msg::UpToDate => {
                    updates.checking = false;
                    updates.status = format!(
                        "{NAME} {} is the newest version.",
                        env!("CARGO_PKG_VERSION")
                    );
                }
                Msg::CheckFailed(error) => {
                    updates.checking = false;
                    updates.status = format!("Could not check: {error}");
                }
                Msg::Log(line) => updates.status = line,
                Msg::Installed => {
                    updates.installing = false;
                    updates.installed = true;
                    updates.status = "Installed. It starts when you close this one.".into();
                }
                Msg::Failed(error) => {
                    updates.installing = false;
                    updates.status = format!("The update failed: {error}");
                }
            }
        }
    }

    fn install_update(&mut self) {
        let wake = self.wake();
        let updates = &mut self.updates;
        let (Some(release), Some(way)) = (updates.available.clone(), update::way()) else {
            return;
        };
        updates.installing = true;
        updates.status = "Starting the download…".into();
        update::install(release, way.clone(), updates.tx.clone(), wake);
    }

    /// A small card in the bottom corner, above the hints, while a newer
    /// version waits.
    pub(super) fn update_notice(&mut self, ctx: &egui::Context) {
        let updates = &self.updates;
        let Some(release) = updates.available.as_ref().filter(|_| !updates.dismissed) else {
            return;
        };
        let title = if updates.installed {
            format!("{NAME} {} is ready", release.version)
        } else {
            format!("{NAME} {} is out", release.version)
        };
        let page = release.page.clone();
        let (installing, installed) = (updates.installing, updates.installed);
        // a check's own line says nothing the title does not
        let status = (installing || installed || updates.status.starts_with("The update failed"))
            .then(|| updates.status.clone());
        let (mut install, mut later, mut restart) = (false, false, false);
        egui::Area::new(egui::Id::new("update-notice"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -56.0))
            .show(ctx, |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(300.0);
                    ui.label(RichText::new(title).font(style::head(22.0)));
                    let status = status.as_deref().or_else(|| {
                        update::way().is_none().then_some(
                            "This copy cannot update itself: it is a development build, or this system does not allow it.",
                        )
                    });
                    if let Some(status) = status {
                        ui.add(egui::Label::new(RichText::new(status).color(style::DIM)).wrap());
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if installed {
                            restart = ui.button("Restart now").clicked();
                        } else if update::way().is_some() {
                            install = ui
                                .add_enabled(!installing, egui::Button::new("Install"))
                                .clicked();
                        } else {
                            ui.hyperlink_to("Download Page", &page);
                        }
                        later = ui.button("Later").clicked();
                    });
                });
            });
        if install {
            self.install_update();
        }
        if later {
            self.updates.dismissed = true;
        }
        if restart {
            // `main` starts the new copy once this one has closed
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}
