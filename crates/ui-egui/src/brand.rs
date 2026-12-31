//! Gradespace PDF's names, and the one place upstream's names become ours on screen.
//!
//! This program is a fork of PdfCraft. Upstream's brand terms (`docs/brand/LICENSE-brand.txt`)
//! ask forks to take the ArtCraft and PdfCraft names and logos off what people see, and allow the
//! plain statement of origin kept in [`ORIGIN`]. Upstream's logo files are gone from `docs/brand/`.
//!
//! Most interface text is a translation key: the English sentence upstream wrote, looked up in the
//! language catalogs. Rewriting those sentences in the source would lose every translation and
//! conflict with each upstream release, so they stay as upstream wrote them and are renamed as
//! they are shown ([`shown`], called from `i18n`). Strings that never pass through `i18n` are
//! renamed in the source by `scripts/gs-rebrand.py`; when one of those is translated after all,
//! `i18n` looks it up under upstream's spelling ([`upstream_key`]). `scripts/gs-brand-check.sh`
//! checks both.

use std::collections::HashMap;
use std::sync::Mutex;

/// The product's name.
pub const PRODUCT: &str = "Gradespace PDF";
/// The suite it belongs to.
pub const SUITE: &str = "Gradespace Suite";
/// The company that publishes it.
pub const COMPANY: &str = "Gradespace Ltd";
/// What the About box says about the product.
pub const BLURB: &str = "Read, fill in, sign, edit and organise PDFs on your own computer.";
/// Where this program comes from. Shown in the About box, and never renamed.
pub const ORIGIN: &str = "Gradespace PDF is based on PdfCraft by the ArtCraft team.";
/// Upstream's copyright line, kept as the licence requires, with ours after it.
pub const COPYRIGHT: &str =
    "MIT OR Apache-2.0. Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors. Gradespace changes copyright (c) 2026 Gradespace Ltd.";
/// The fork's source.
pub const SOURCE_URL: &str = "https://github.com/thegradespace/pdf";
/// Where problems with this fork are reported.
pub const ISSUES_URL: &str = "https://github.com/thegradespace/pdf/issues";
/// Where each version and what changed in it is listed.
pub const RELEASES_URL: &str = "https://github.com/thegradespace/pdf/releases";
/// Where people write for help.
pub const SUPPORT_EMAIL: &str = "support@thegradespace.com";
/// Upstream's source.
pub const UPSTREAM_URL: &str = "https://github.com/storytold/pdfcraft";

/// Gradespace blue, the interface accent (the app's own red is for its icon only).
pub const ACCENT: [u8; 3] = [0x24, 0x1A, 0xD0];

/// Whether the interface offers a community chat. Upstream's buttons open upstream's Discord, where
/// nobody can help with this fork, so they are hidden until Gradespace has a place of its own.
pub const COMMUNITY_CHAT: bool = false;

/// The Gradespace look: every surface, line, text and accent colour in light and dark, and the
/// corner shapes. One file, so the brand is changed in one place; `craft-theme check` validates it.
/// `None` only if the file built into the app does not parse, which a test rules out; the app then
/// keeps the library's own look.
pub fn theme() -> Option<std::sync::Arc<craft::theme::ThemeDef>> {
    static THEME: std::sync::LazyLock<Option<std::sync::Arc<craft::theme::ThemeDef>>> = std::sync::LazyLock::new(|| {
        craft::theme::format::parse(include_bytes!("gradespace-theme.json")).ok().map(|file| std::sync::Arc::new(file.theme))
    });
    THEME.clone()
}

/// Upstream's names and ours, longest first so "PdfCraft Nightly" is not half-renamed.
const RENAMES: &[(&str, &str)] = &[
    ("PdfCraft Nightly", "Gradespace PDF Nightly"),
    ("ArtCraft Launcher", SUITE),
    ("PdfCraft", PRODUCT),
    ("PDFCraft", PRODUCT),
    ("ArtCraft", "Gradespace"),
];

/// Gradespace's wording for upstream's English, shown in place of it: sentence case and UK spelling. Like the names,
/// the English stays the catalogs' key and is reworded only as it is shown, so no translation is lost; a translated
/// string is never one of these. Command ids and PDF-standard terms are not reworded.
const WORDING: &[(&str, &str)] = &[
    // Home
    ("Pinned Tools", "Pinned tools"),
    ("Pin your favorite tools here for quick access.", "Pin your favourite tools here for quick access."),
    // Tools and their categories (All tools, Home's cards)
    ("Organize pages", "Organise pages"),
    ("Create & Edit", "Create & edit"),
    ("Review & Compare", "Review & compare"),
    ("Forms & Signatures", "Forms & signatures"),
    ("Protect & Standardize", "Protect & standardise"),
    ("Customize & Automate", "Customise & automate"),
    // PDF Optimizer's tabs
    ("Color Images", "Colour images"),
    ("Grayscale Images", "Greyscale images"),
    ("Monochrome Images", "Monochrome images"),
    ("Discard Objects", "Discard objects"),
    ("Discard User Data", "Discard user data"),
    ("Clean Up", "Clean up"),
    // Options
    ("General & Interface", "General & interface"),
    ("Show Page Edge Shadows", "Show page edge shadows"),
];

/// Gradespace's wording of `text` ([`WORDING`]), if it has one.
pub fn worded(text: &str) -> Option<&'static str> {
    WORDING.iter().find(|(theirs, _)| *theirs == text).map(|(_, ours)| *ours)
}

/// Text that states where the program comes from or who holds its copyright stays as written.
fn kept_as_written(text: &str) -> bool {
    text.contains("based on PdfCraft by the ArtCraft team") || text.contains("Copyright (c)")
}

/// Whether `text` names upstream's product or team.
pub fn names_upstream(text: &str) -> bool {
    text.contains("PdfCraft") || text.contains("PDFCraft") || text.contains("ArtCraft")
}

/// `text` with upstream's names replaced by ours.
pub fn renamed(text: &str) -> String {
    if let Some(ours) = worded(text) {
        return ours.to_string();
    }
    if !names_upstream(text) || kept_as_written(text) {
        return text.to_string();
    }
    RENAMES.iter().fold(text.to_string(), |text, (theirs, ours)| text.replace(theirs, ours))
}

/// The translation key upstream wrote for `text`, a string `scripts/gs-rebrand.py` renamed in the
/// source (`None` when it names none of ours). The catalogs know upstream's spelling only.
pub fn upstream_key(text: &str) -> Option<String> {
    if !text.contains("Gradespace") {
        return None;
    }
    let back = [("Gradespace PDF Nightly", "PdfCraft Nightly"), (SUITE, "ArtCraft Launcher"), (PRODUCT, "PdfCraft"), ("Gradespace", "ArtCraft")];
    Some(back.iter().fold(text.to_string(), |text, (ours, theirs)| text.replace(ours, theirs)))
}

/// `text` as the interface shows it: upstream's names replaced by ours. Text that names neither
/// comes back as it is. A renamed string is kept for the life of the program, once per distinct
/// string (a few dozen, the interface strings that name the product), so callers can go on
/// holding a plain `&str`.
pub fn shown(text: &str) -> &str {
    if let Some(ours) = worded(text) {
        return ours;
    }
    if !names_upstream(text) || kept_as_written(text) {
        return text;
    }
    kept(text)
}

/// [`renamed`] `text`, kept for the life of the program (once per distinct string).
pub fn kept(text: &str) -> &'static str {
    static SHOWN: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);
    let mut shown = SHOWN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let shown = shown.get_or_insert_with(HashMap::new);
    if let Some(ours) = shown.get(text) {
        return ours;
    }
    let ours: &'static str = Box::leak(renamed(text).into_boxed_str());
    shown.insert(text.to_string(), ours);
    ours
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gradespace_theme_file_is_valid() {
        assert!(theme().is_some());
    }

    #[test]
    fn upstream_names_become_ours() {
        assert_eq!(shown("About PdfCraft"), "About Gradespace PDF");
        assert_eq!(shown("PdfCraft Nightly is managed by ArtCraft Launcher."), "Gradespace PDF Nightly is managed by Gradespace Suite.");
        assert_eq!(shown("Join the ArtCraft community"), "Join the Gradespace community");
        assert_eq!(shown("Save"), "Save");
        assert_eq!(renamed("Welcome to PdfCraft"), "Welcome to Gradespace PDF");
    }

    #[test]
    fn upstream_wording_becomes_ours() {
        assert_eq!(shown("Pinned Tools"), "Pinned tools");
        assert_eq!(shown("Pin your favorite tools here for quick access."), "Pin your favourite tools here for quick access.");
        assert_eq!(shown("General & Interface"), "General & interface");
        assert_eq!(crate::i18n::t("Organize pages"), "Organise pages");
        assert_eq!(shown("Organize"), "Organize", "only whole strings are reworded");
        for (theirs, ours) in WORDING {
            assert_ne!(theirs, ours);
            assert!(!ours.contains("favorite") && !ours.contains("ize"), "{ours:?}");
        }
    }

    #[test]
    fn a_renamed_source_string_is_looked_up_under_upstreams_key() {
        assert_eq!(upstream_key("About Gradespace PDF").as_deref(), Some("About PdfCraft"));
        assert_eq!(upstream_key("Gradespace PDF on GitHub").as_deref(), Some("PdfCraft on GitHub"));
        assert_eq!(upstream_key("Save"), None);
    }

    #[test]
    fn a_renamed_string_is_kept_once() {
        let (a, b) = (shown("Quit PdfCraft"), shown("Quit PdfCraft"));
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn origin_and_copyright_are_never_renamed() {
        assert_eq!(shown(ORIGIN), ORIGIN);
        assert_eq!(shown(COPYRIGHT), COPYRIGHT);
        assert!(ORIGIN.contains("based on PdfCraft by the ArtCraft team"));
        assert!(COPYRIGHT.contains("ArtCraft Team and the PdfCraft contributors"));
    }

    #[test]
    fn interface_text_names_us() {
        for key in ["Welcome to PdfCraft", "Files you open in PdfCraft appear here", "Join the ArtCraft community", "About PdfCraft"] {
            let text = crate::i18n::t(key);
            assert!(!names_upstream(text), "{key:?} shows {text:?}");
        }
        assert_eq!(crate::APP_INFO.name, PRODUCT);
        assert_eq!(crate::i18n::t("Welcome to PdfCraft"), "Welcome to Gradespace PDF");
    }

    #[test]
    fn translated_text_is_renamed_as_it_is_shown() {
        use crate::i18n::{Lang, tr};
        for lang in Lang::all() {
            for key in ["About PdfCraft", "Welcome to PdfCraft", "Files you open in PdfCraft appear here"] {
                let text = tr(lang, key);
                assert!(!names_upstream(text), "{} shows {text:?} for {key:?}", lang.code());
            }
        }
    }

    #[test]
    fn no_command_label_names_upstream() {
        let mut walked = 0;
        for spec in pdfcraft_engine::commands::COMMANDS {
            walked += 1;
            let label = crate::i18n::menu_label(spec.id, spec.label);
            assert!(!names_upstream(&label), "{}: {label:?}", spec.id);
        }
        assert!(walked > 100, "the registry was walked: {walked}");
    }

    #[test]
    fn no_link_points_at_upstreams_site_or_chat() {
        for link in pdfcraft_engine::links::LINKS {
            assert!(!link.url.contains("getartcraft.com") && !link.url.contains("discord.gg"), "{}", link.url); // brand-ok: checks they are gone
            assert!(!names_upstream(crate::i18n::t(link.label)), "{}", link.label);
        }
    }
}
