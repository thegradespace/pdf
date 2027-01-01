//! Help ▸ Help and privacy: where to get help, what stays on this computer and what goes online,
//! the licences of the open source work inside, and what changed in this version. The same words
//! as the page of that name in the other Gradespace apps.

use craft::ui::buttons::Button;
use craft::ui::contract::{Show as _, ShowContainer as _};
use craft::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;
use egui::{CornerRadius, Frame, Margin, Stroke, Ui};

use crate::PdfCraftApp;
use crate::brand;

/// Wide enough for a comfortable line of text, and no wider.
const CARD_WIDTH: f32 = 470.0;

const PRIVACY: [&str; 5] = [
    "Your PDFs stay on this computer. There is no account, no tracking and no Assistant.",
    "These are the only things that use a network, and only when you use them:",
    "•  Sign on phone or iPad connects to that device over your own Wi-Fi while its window is open. Nothing goes to the internet.",
    "•  Links you press open in your browser.",
    "Work you haven't saved is copied to a private folder on this computer, so a crash doesn't lose it. The copy goes when you save or close. A protected PDF's copy stays protected.",
];

/// What a button asks for, done once the dialog is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Ask {
    Url(String),
    Command(&'static str),
}

/// The page, owned by the dialog host.
pub(crate) struct HelpDialog {
    id: DialogId,
    ask: Option<Ask>,
}

fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    let v = ui.visuals();
    let frame = Frame::new().fill(v.faint_bg_color).stroke(Stroke::new(1.0, v.weak_text_color().gamma_multiply(0.45)));
    frame.corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(14)).show(ui, |ui| {
        ui.set_width(ui.available_width().min(CARD_WIDTH));
        ui.spacing_mut().item_spacing.y = 7.0;
        Text::new(title.to_string()).role(TypeRole::Heading).show(ui);
        body(ui);
    });
}

impl StackDialog for HelpDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn key(&self) -> Option<&str> {
        Some("help-and-privacy")
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let mut ask = None;
        let close = FooterButton::new(tl!("Close").to_string(), DialogRole::Accept);
        let shown = Dialog::new(tl!("Help and privacy")).buttons([close]).show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| {
                let version = pdfcraft_engine::build_info::version();
                Text::new(format!("{} {version}. Early access. Made by {}.", brand::PRODUCT, brand::COMPANY)).show(ui);
                card(ui, "Get help", |ui| {
                    Text::new(format!("Write to {}. Say what you were doing and what you saw.", brand::SUPPORT_EMAIL)).show(ui);
                    ui.horizontal_wrapped(|ui| {
                        if Button::new("Email support").show(ui).clicked() {
                            ask = Some(Ask::Url(format!("mailto:{}", brand::SUPPORT_EMAIL)));
                        }
                        if Button::new(tl!("Keyboard shortcuts")).show(ui).clicked() {
                            ask = Some(Ask::Command("help.shortcuts"));
                        }
                    });
                });
                card(ui, "Support Gradespace", |ui| {
                    Text::new(crate::support::WORDS).show(ui);
                    ui.horizontal_wrapped(|ui| {
                        if Button::new("Star on GitHub").show(ui).clicked() {
                            ask = Some(Ask::Url(brand::SOURCE_URL.to_string()));
                        }
                        if Button::new("Leave a tip").show(ui).clicked() {
                            ask = Some(Ask::Url(crate::support::TIP_URL.to_string()));
                        }
                    });
                });
                card(ui, "Privacy", |ui| {
                    for text in PRIVACY {
                        Text::new(text).show(ui);
                    }
                });
                card(ui, "Licences", |ui| {
                    Text::new(brand::ORIGIN).show(ui);
                    Text::new("It is built on open source work by many people. Their licences are inside this app in full.").show(ui);
                    ui.horizontal_wrapped(|ui| {
                        #[cfg(not(target_arch = "wasm32"))]
                        if let Some(folder) = licences_folder()
                            && Button::new("Show the licences").show(ui).clicked()
                        {
                            ask = Some(Ask::Url(folder_url(&folder)));
                        }
                        if Button::new("About and credits").show(ui).clicked() {
                            ask = Some(Ask::Command("help.about"));
                        }
                    });
                });
                card(ui, "What's new", |ui| {
                    Text::new("The changes in each version are listed on our releases page.").show(ui);
                    if Button::new("See what changed").show(ui).clicked() {
                        ask = Some(Ask::Url(brand::RELEASES_URL.to_string()));
                    }
                });
            });
        });
        if ask.is_some() {
            self.ask = ask;
        }
        shown.output.result(|| ())
    }
}

impl PdfCraftApp {
    /// Opens Help and privacy (Help ▸ Help and privacy, `help.privacy`).
    pub(crate) fn open_help(&mut self) {
        crate::dialogs::host::open(self, HelpDialog { id: dialog_id("help-and-privacy"), ask: None });
    }

    /// Does what a button on the open page asked for.
    pub(crate) fn help_pass(&mut self, ctx: &egui::Context) {
        match self.dialogs.get_mut::<HelpDialog>().and_then(|d| d.ask.take()) {
            #[cfg(not(target_arch = "wasm32"))]
            Some(Ask::Url(url)) if !url.starts_with("https:") && open_outside(&url) => {}
            Some(Ask::Url(url)) => self.open_url(&url),
            Some(Ask::Command(id)) => {
                self.dialogs.cancel::<HelpDialog>(ctx);
                self.execute(ctx, id);
            }
            None => {}
        }
    }
}

/// The `Licences` folder packed inside the app (`scripts/gs-licences.py`), when this is a packed
/// copy: `Contents/Resources/Licences` in a Mac app, `Licences` beside the program elsewhere.
#[cfg(not(target_arch = "wasm32"))]
fn licences_folder() -> Option<std::path::PathBuf> {
    static FOLDER: std::sync::LazyLock<Option<std::path::PathBuf>> = std::sync::LazyLock::new(|| {
        let program = std::env::current_exe().ok()?;
        let beside = program.parent()?;
        [beside.parent().map(|contents| contents.join("Resources/Licences")), Some(beside.join("Licences"))]
            .into_iter()
            .flatten()
            .find(|p| p.is_dir())
    });
    FOLDER.clone()
}

/// Opens an email address in the mail program, or a folder in the file manager: the browser is the
/// wrong place for either, and everything `ctx.open_url` opens goes there. `false` when it can't.
#[cfg(not(target_arch = "wasm32"))]
fn open_outside(target: &str) -> bool {
    use std::process::{Command, Stdio};
    let program = if cfg!(target_os = "macos") {
        "/usr/bin/open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    match Command::new(program).arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => {
            let _ = std::thread::spawn(move || child.wait());
            true
        }
        Err(e) => {
            log::warn!("can't open {target}: {e}");
            false
        }
    }
}

/// `folder` as a `file:` address, for the system to open.
#[cfg(not(target_arch = "wasm32"))]
fn folder_url(folder: &std::path::Path) -> String {
    let text = folder.to_string_lossy().replace('\\', "/");
    let mut url = String::from(if text.starts_with('/') { "file://" } else { "file:///" });
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':') {
            url.push(char::from(b));
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_and_privacy_opens_and_its_buttons_work() {
        let ctx = egui::Context::default();
        let mut app = PdfCraftApp::for_unit_tests();
        assert!(app.execute(&ctx, "help.privacy"));
        assert!(app.dialogs.is_open::<HelpDialog>());
        app.dialogs.get_mut::<HelpDialog>().unwrap().ask = Some(Ask::Url(brand::RELEASES_URL.into()));
        app.help_pass(&ctx);
        assert_eq!(app.pending_urls, [brand::RELEASES_URL]);
        app.dialogs.get_mut::<HelpDialog>().unwrap().ask = Some(Ask::Command("help.about"));
        app.help_pass(&ctx);
        assert!(app.dialogs.is_open::<craft::ui::patterns::form_dialogs::HostedAbout>());
    }

    #[test]
    fn a_folder_with_spaces_is_a_valid_address() {
        assert_eq!(folder_url(std::path::Path::new("/Apps/Gradespace PDF.app/x")), "file:///Apps/Gradespace%20PDF.app/x");
    }
}
