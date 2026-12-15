//! "Are You Sure?": the one question before a greyed row's action is done
//! anyway. It says what would be replaced; No is where the focus starts, and
//! Esc, B and a click outside are No too.

use super::{App, chrome, pad::Nav, short};
use crate::style;
use eframe::egui::{self, Color32, Frame, Margin, RichText, vec2};
use launcher::runtime::Runtime;

/// What Yes would do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Sure {
    /// Download the runtime again and replace the folder in use.
    Reinstall,
    /// Run the runtime's first-time setup again.
    SetupAgain,
}

pub(super) struct Confirm {
    what: Sure,
    text: String,
    /// The button the keyboard or pad is on: 0 is Yes, 1 is No.
    choice: usize,
}

impl Sure {
    fn yes(self) -> &'static str {
        match self {
            Sure::Reinstall => "Yes, Reinstall",
            Sure::SetupAgain => "Yes, Run Setup Again",
        }
    }
}

const NO: &str = "No, Keep Things As They Are";

impl App {
    /// Opens the question for `what`.
    pub(super) fn ask(&mut self, what: Sure) {
        if self.confirm.is_some() {
            return;
        }
        let text = self.sure_text(what);
        self.confirm = Some(Confirm {
            what,
            text,
            choice: 1,
        });
    }

    /// What would change, as far as the code goes and no further.
    fn sure_text(&self, what: Sure) -> String {
        let runtime = self.config.runtime;
        let name = runtime.name();
        let vodka = runtime == Runtime::Vodka;
        match what {
            Sure::Reinstall => {
                let (tag, at) = self
                    .install
                    .larp(self.config.entry().prerelease)
                    .map_or_else(
                        || ("the newest version".to_owned(), "the folder in use".to_owned()),
                        |a| (a.tag.clone(), short(&self.install_root().join(&a.tag))),
                    );
                let mut text = format!(
                    "This downloads {name} {tag} again, checks it against GitHub's SHA-256 and replaces the folder {at} with the new copy.\n\nAnything you changed or added inside that folder is lost, for example edited scripts or files you put there"
                );
                text.push_str(if vodka {
                    ", and Microsoft's shader compiler from First-Time Setup, so you would run First-Time Setup again. Your saves, settings and launch options are kept elsewhere and stay as they are."
                } else if cfg!(windows) {
                    ". LARP keeps your saves, settings and shader cache inside this folder: LARP's own update script copies them into the new one."
                } else {
                    ", such as VISE with its scripts and plugins. Your saves, settings and launch options are kept elsewhere and stay as they are."
                });
                text.push_str(
                    "\n\nIf the download, unpacking or copying fails, the folder you have now is put back as it was.",
                );
                text
            }
            Sure::SetupAgain => {
                if vodka {
                    "This runs Vodka's linux/setup.sh again. It downloads Microsoft's shader compiler into the Vodka folder again, so a copy that is there now may be replaced. You need Proton and umu-launcher installed.".to_owned()
                } else {
                    "This runs LARP's linux/setup.sh again: it makes the Proton prefix, installs Microsoft's d3dcompiler and links the DLSS files. The launcher deletes nothing itself, but the script works inside the Proton prefix you have now, so it may undo changes you made there by hand. You need Proton and umu-launcher installed.".to_owned()
                }
            }
        }
    }

    /// Yes: does it, once.
    fn confirmed(&mut self, what: Sure) {
        match what {
            Sure::Reinstall => self.reinstall(),
            Sure::SetupAgain => self.run_setup(),
        }
    }

    /// The keyboard and pad while the question is open.
    pub(super) fn confirm_input(&mut self, ctx: &egui::Context) {
        let (mut navs, used_keyboard) = Self::keys(ctx, false);
        if used_keyboard {
            self.pad.used_keyboard();
        }
        let (focused, now) = ctx.input(|i| (i.focused, i.time));
        navs.extend(self.pad.poll(focused, self.game_running(), now));
        for nav in navs {
            let Some(confirm) = &mut self.confirm else {
                return;
            };
            match nav {
                Nav::Left | Nav::Right | Nav::Up | Nav::Down => confirm.choice = 1 - confirm.choice,
                Nav::Select if confirm.choice == 0 => {
                    let what = confirm.what;
                    self.confirm = None;
                    self.confirmed(what);
                }
                Nav::Select | Nav::Back => self.confirm = None,
                _ => {}
            }
        }
    }

    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else {
            return;
        };
        let (what, choice, text) = (confirm.what, confirm.choice, confirm.text.clone());
        let mut yes = false;
        let mut no = false;
        let mut area = ctx.content_rect();
        area.min.y += chrome::HEADROOM;
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, "confirm-dim".into()))
            .rect_filled(area, 0.0, Color32::from_black_alpha(130));
        let frame = Frame::NONE
            .fill(Color32::from_rgba_unmultiplied(24, 10, 32, 250))
            .corner_radius(4)
            .inner_margin(Margin::same(20));
        let modal = egui::Modal::new("confirm".into())
            .frame(frame)
            .backdrop_color(Color32::TRANSPARENT)
            .show(ctx, |ui| {
                ui.set_width(640.0_f32.min(area.width() - 80.0));
                ui.label(RichText::new("ARE YOU SURE?").font(style::head(30.0)));
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, style::PINK);
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new(&text).size(14.5)).wrap());
                ui.add_space(14.0);
                let button = |ui: &mut egui::Ui, text: &str, on: bool| {
                    ui.add(
                        egui::Button::new(RichText::new(text.to_uppercase()).font(style::head(21.0)))
                            .selected(on)
                            .min_size(vec2(250.0, 36.0)),
                    )
                    .clicked()
                };
                ui.horizontal_wrapped(|ui| {
                    yes = button(ui, what.yes(), choice == 0);
                    no = button(ui, NO, choice == 1);
                });
            });
        no |= modal.should_close();
        if yes {
            self.confirm = None;
            self.confirmed(what);
        } else if no {
            self.confirm = None;
        }
    }
}
