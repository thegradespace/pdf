//! Help ▸ Check for updates and the check at start, through `craft_update`: the flow itself is its
//! `Updater`; this module feeds it the app's unsaved-work facts and carries out what it asks for,
//! and shows the outcome of a check in `UpdateCheckDialog` on the app's `DialogHost`.

// PLAN: `craft::update` needs the `update` feature of the craft facade in crates/ui-egui/Cargo.toml (pdf-hub-w1, L-206).
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::dialog::DialogResult;
#[cfg(not(target_arch = "wasm32"))]
use craft::update::stack_dialogs::{CheckChoice, UpdateCheckDialog};
#[cfg(not(target_arch = "wasm32"))]
use craft::update::updater::{Action, Status};

use crate::PdfCraftApp;

/// Where Gradespace PDF's releases are listed.
pub const RELEASES_PAGE: &str = "https://github.com/thegradespace/pdf/releases";

/// Gradespace PDF: the answer to every update check. Upstream's updater would fetch upstream's
/// release and replace this program with it, so the check is answered here and nothing is
/// contacted. Gradespace's own update channel replaces this.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn gradespace_check() -> craft::update::updater::CheckSource {
    let why = "This copy of Gradespace PDF does not update itself. New versions come from Gradespace.".to_string();
    std::sync::Arc::new(move || Err(why.clone().into()))
}

/// What Help ▸ Check for updates says in the Gradespace build: the version, and that updates come from Gradespace.
/// A plain notice, since nothing failed.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn gradespace_notice() -> String {
    crate::i18n::fmt(
        tl!("{product} {version}. Updates come from Gradespace; this copy does not update itself. New versions are at thegradespace.com."),
        &[("product", crate::brand::PRODUCT), ("version", &pdfcraft_engine::build_info::version())],
    )
    .to_string()
}

impl PdfCraftApp {
    /// Whether the app asks for a newer release on its first frame (off until the desktop app turns it on).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_startup_update_check(&mut self, on: bool) {
        self.startup_check = on;
    }

    /// Help ▸ Check for updates: ask for the latest release. The result dialog opens while the
    /// updater's status is not idle ([`Self::update_logic`]).
    pub fn check_for_updates(&mut self) {
        // Gradespace PDF: nothing is checked, so the answer is a plain notice of the version and where updates come
        // from, not the update dialog's failed check.
        #[cfg(not(target_arch = "wasm32"))]
        if self.gradespace_updates {
            let alert = craft::ui::dialog::Alert::new(tl!("Check for updates"), gradespace_notice()).ok_label(tl!("Close"));
            self.dialogs.open(craft::ui::dialog::HostedAlert::new(alert));
            return;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.updater.check_now();
        #[cfg(target_arch = "wasm32")]
        self.open_url(RELEASES_PAGE);
    }

    /// One frame of the update flow, before the dialog host runs: starts the checks, drives the
    /// startup prompt, shows the result of a check and carries out what they ask for.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn update_logic(&mut self, ctx: &egui::Context) {
        self.updater.tick(ctx);
        // Settled on the first frame: a preference turned on later waits for the next start.
        if std::mem::take(&mut self.startup_check) && self.update_check_at_start {
            self.updater.check_at_start();
        }
        // Answer any closed check-result dialog before `show_update_check`, so dismissing or
        // restarting does not immediately reopen the dialog while `status` is still non-idle.
        let dirty: Vec<usize> = (0..self.views.len()).filter(|&i| self.has_unsaved_work(i)).collect();
        self.answer_update_check(ctx, dirty.is_empty());
        self.show_update_check(ctx);

        // The restart helper is scheduled before the app closes, so no update starts over unsaved work.
        let can_save = dirty.iter().all(|&i| self.saves_in_place(i));
        match self.updater.run_with_save(&mut self.dialogs, dirty.is_empty(), can_save) {
            Action::OpenUrl(url) => self.open_url(&url),
            Action::Close => {
                self.request_quit(ctx);
            }
            // `None`, and any later action this app doesn't know: nothing to do this frame.
            _ => {}
        }
        if self.updater.take_save_request() {
            let mut saved = true;
            for &i in &dirty {
                saved &= self.save_view(ctx, i, crate::editing::SaveTarget::InPlace);
            }
            if !saved {
                // The save path has told the user why.
                self.updater.save_stopped(None);
            }
        }
    }

    /// Without an updater the web build has nothing to run.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn update_logic(&mut self, _ctx: &egui::Context) {}

    /// Whether tab `index` saves in place without a question: it has a path that is no mail
    /// temporary copy and none read back from a recovery sidecar.
    #[cfg(not(target_arch = "wasm32"))]
    fn saves_in_place(&self, index: usize) -> bool {
        let Some(view) = self.views.get(index) else { return false };
        let path = self.session.get(view.id).and_then(|d| d.path.as_deref());
        path.is_some_and(|p| !craft::dialogs::save::is_mail_temp_copy(std::path::Path::new(p))) && !self.recovered_paths.contains(&view.id)
    }

    /// Keeps the check-result dialog on the host while the updater has something to report, and
    /// feeds it.
    #[cfg(not(target_arch = "wasm32"))]
    fn show_update_check(&mut self, ctx: &egui::Context) {
        if matches!(self.updater.status(), Status::Idle) {
            if self.dialogs.is_open::<UpdateCheckDialog>() {
                self.dialogs.cancel::<UpdateCheckDialog>(ctx);
                let _ = self.dialogs.take::<UpdateCheckDialog>();
            }
            return;
        }
        if !self.dialogs.is_open::<UpdateCheckDialog>() {
            self.dialogs.open(UpdateCheckDialog::new(env!("CARGO_PKG_VERSION")));
        }
        let (status, installing, message) = (self.updater.status().clone(), self.updater.is_installing(), self.updater.status_message());
        if let Some(dialog) = self.dialogs.get_mut::<UpdateCheckDialog>() {
            dialog.set_status(status);
            dialog.set_installing(installing);
            dialog.set_message(message);
        }
    }

    /// Carries out the answer to the check-result dialog. With unsaved changes Restart to Update
    /// dismisses the result and asks about them through the quit path; Cancel there leaves the
    /// update ready.
    #[cfg(not(target_arch = "wasm32"))]
    fn answer_update_check(&mut self, ctx: &egui::Context, clean: bool) {
        let choice = match self.dialogs.take::<UpdateCheckDialog>() {
            Some(DialogResult::Ok(choice)) => choice,
            // The dialog host sends Cancel when it closes a dialog from outside (for example,
            // Escape). Consume it as Close so the last non-idle status doesn't reopen it.
            Some(DialogResult::Cancel) => CheckChoice::Close,
            _ => return,
        };
        match choice {
            CheckChoice::Close => self.updater.dismiss_status(),
            CheckChoice::CheckNow | CheckChoice::CheckAgain => self.updater.check_now(),
            CheckChoice::Update => {
                self.updater.request_install(clean);
            }
            CheckChoice::Download => self.open_url(RELEASES_PAGE),
            CheckChoice::RestartToUpdate if clean => self.updater.restart_to_update(),
            CheckChoice::RestartToUpdate => {
                self.updater.dismiss_status();
                self.request_quit(ctx);
            }
            _ => {}
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod gradespace_updates {
    #[test]
    fn the_update_check_never_reaches_the_network_and_names_us() {
        let error = super::gradespace_check()().err().map(|e| e.to_string()).unwrap_or_default();
        assert!(error.contains("Gradespace PDF does not update itself"), "{error}");
    }

    /// Help ▸ Check for updates in the Gradespace build is a plain notice with the version and where updates come from:
    /// no check runs, so no failure is reported and the update dialog stays closed.
    #[test]
    fn check_for_updates_is_a_plain_notice() {
        use craft::update::stack_dialogs::UpdateCheckDialog;
        use craft::update::updater::Status;
        let mut app = crate::PdfCraftApp::for_unit_tests();
        app.gradespace_updates = true;
        app.check_for_updates();
        assert!(app.dialogs.is_open::<craft::ui::dialog::HostedAlert>(), "the notice opens");
        assert_eq!(app.updater.status(), &Status::Idle, "no check ran");
        assert!(!app.dialogs.is_open::<UpdateCheckDialog>(), "the update dialog stays closed");
        let notice = super::gradespace_notice();
        assert!(notice.starts_with("Gradespace PDF "), "{notice}");
        assert!(!crate::brand::names_upstream(&notice), "{notice}");
    }
}
