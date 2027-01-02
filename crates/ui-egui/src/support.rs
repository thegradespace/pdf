//! The card that asks for a star on GitHub or a tip.
//!
//! It shows once for the whole Gradespace suite: after a save or an export, when a Gradespace app
//! has been used on [`DAYS`] different days. The apps share one small record on this computer
//! ([`shared_record`]); nothing is sent anywhere. Help ▸ Help and privacy has the same two links.

use std::path::{Path, PathBuf};

use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::Dialog;
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use egui::{Align2, Ui, vec2};

use crate::PdfCraftApp;

/// How many different days of use come before the card.
const DAYS: usize = 5;
/// Where a tip is left (a tip, never a donation: Stripe keeps donations for charities).
/// Gradespace's own page, which leads to the payment service, so that service can change without
/// a new version of each app.
pub const TIP_URL: &str = "https://thegradespace.com/suite/support";
/// What the card and the Help page say.
pub(crate) const WORDS: &str = "It is free, and made by a small team. A star on GitHub or a tip helps us keep improving it.";

/// What the card keeps between passes. Without a record (tests, the web) it never shows by itself.
#[derive(Default)]
pub(crate) struct State {
    record: Option<PathBuf>,
    open: bool,
}

/// The record every Gradespace app shares: in `Gradespace` beside the app's own settings folder.
/// A settings folder chosen for an isolated run keeps a record of its own.
pub fn shared_record(settings: &Path, own_names: &[&str]) -> PathBuf {
    let own = settings.file_name().and_then(|n| n.to_str()).is_some_and(|n| own_names.contains(&n));
    let folder = if own { settings.with_file_name("Gradespace") } else { settings.to_path_buf() };
    folder.join("support.txt")
}

/// Notes a day of use, and says whether to ask now. It answers yes once: the answer is written
/// first, and a record that cannot be written means no card, so nobody is asked again and again.
fn ask_on(record: &Path, day: u64) -> bool {
    let text = match std::fs::read_to_string(record) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return false,
    };
    let mut lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.contains(&"asked") {
        return false;
    }
    let today = day.to_string();
    if !lines.contains(&today.as_str()) {
        lines.push(&today);
    }
    let ask = lines.len() >= DAYS;
    if ask {
        lines.push("asked");
    }
    let text = lines.join("\n") + "\n";
    if let Some(folder) = record.parent()
        && std::fs::create_dir_all(folder).is_err()
    {
        return false;
    }
    std::fs::write(record, text).is_ok() && ask
}

/// A document was written to its file: that may bring the card up.
pub(crate) fn saved(app: &mut PdfCraftApp) {
    app.recent_share.saved();
    let Some(record) = &app.support.record else { return };
    let day = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |t| t.as_secs() / 86_400);
    if ask_on(record, day) {
        app.support.open = true;
    }
}

impl PdfCraftApp {
    /// Where the suite's record is; the desktop app sets it, so only it ever asks.
    pub fn set_support_record(&mut self, record: PathBuf) {
        self.recent_share.beside(&record);
        self.support.record = Some(record);
    }
    /// Shows the card now.
    pub fn show_support(&mut self) {
        self.support.open = true;
    }
}

/// The card, at the bottom end of the window. It waits while a dialog is open.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    if !app.support.open || !app.dialogs.is_empty() {
        return;
    }
    let pad = f32::from(ui.style().spacing.window_margin.left);
    let area = ui.ctx().content_rect();
    let at = area.right_bottom() + vec2(-pad, -pad - 28.0);
    let mut open = true;
    let mut link = None;
    let mut done = false;
    Dialog::new("Support Gradespace").modeless().first_place(at, Align2::RIGHT_BOTTOM).opened(Bind::bound(&mut open)).show(ui, |ui, _| {
        Text::new(format!("Enjoying Gradespace PDF? {WORDS}")).show(ui);
        Row::new().show(ui, |ui, _| {
            let star = Button::new("Star on GitHub").variant(craft::theme::Variant::PRIMARY);
            if star.show(ui).clicked() {
                link = Some(crate::brand::SOURCE_URL);
            }
            if Button::new("Leave a tip").show(ui).clicked() {
                link = Some(TIP_URL);
            }
            if Button::new("No thanks").show(ui).clicked() {
                done = true;
            }
        });
    });
    if let Some(url) = link {
        app.open_url(url);
    }
    if done || link.is_some() || !open {
        app.support.open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gs-support-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn asks_on_the_fifth_day_and_never_again() {
        let dir = folder("days");
        let record = dir.join("Gradespace/support.txt");
        // The same day many times is one day.
        let asked: Vec<bool> = [1, 1, 1, 1, 1, 2, 3, 4, 4, 9, 9, 10, 11].iter().map(|d| ask_on(&record, *d)).collect();
        assert_eq!(asked.iter().position(|a| *a), Some(9), "{asked:?}");
        assert_eq!(asked.iter().filter(|a| **a).count(), 1, "{asked:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_record_that_cannot_be_written_never_asks() {
        let dir = folder("blocked");
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(dir.join("file"), "x").expect("file");
        let record = dir.join("file/support.txt");
        assert!((0..20).all(|d| !ask_on(&record, d)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_apps_share_one_record_and_an_isolated_run_keeps_its_own() {
        let names = ["Gradespace PDF"];
        assert_eq!(shared_record(Path::new("/s/Gradespace PDF"), &names), Path::new("/s/Gradespace/support.txt"));
        assert_eq!(shared_record(Path::new("/tmp/run"), &names), Path::new("/tmp/run/support.txt"));
    }
}
