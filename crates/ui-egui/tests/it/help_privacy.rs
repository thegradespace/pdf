//! Help ▸ Help and privacy: opens from the menu command, says what goes online, and fits a small window.

use egui_kittest::{Harness, kittest::Queryable as _};

use crate::support::AppHarness as _;

#[test]
fn help_and_privacy_opens_and_says_what_goes_online() {
    let shots = std::env::var("PDFCRAFT_SHOTS").ok();
    let _gpu = shots.as_ref().map(|_| crate::gpu());
    for (size, name) in [(egui::vec2(1280.0, 800.0), "normal"), (egui::vec2(800.0, 600.0), "small")] {
        for theme in ["light", "dark"] {
            let mut h = Harness::builder().with_size(size).build_eframe(|cc| {
                crate::support::install_runtime(&cc.egui_ctx);
                let mut app = crate::control::new_app();
                app.set_option(&cc.egui_ctx, "language", "en").unwrap();
                app.set_option(&cc.egui_ctx, "theme", theme).unwrap();
                app
            });
            h.run_steps(4);
            assert!(h.execute("help.privacy"));
            h.run_steps(4);
            h.get_by_label("Get help");
            h.get_by_label_contains("no account, no tracking");
            h.get_by_label("Email support");
            if let Some(dir) = &shots {
                h.render().unwrap().save(format!("{dir}/help-{name}-{theme}.png")).unwrap();
            }
            h.get_by_label("Close").click();
            h.run_steps(3);
            assert!(h.query_by_label("Email support").is_none(), "closed");
        }
    }
}
