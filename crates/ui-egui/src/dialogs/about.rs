//! Help ▸ About: the framework's hosted About dialog over the app's info and the baked credits.

use craft::behavior::IconId;
use craft::ui::patterns::form_dialogs::{AboutInfo, AboutLink, AboutTab, HostedAbout};

use crate::PdfCraftApp;
use crate::brand;

/// What the About tab shows: Gradespace PDF's name, blurb, origin and version, and its links. No
/// mark or wordmark: upstream's are not ours to show (`docs/brand/LICENSE-brand.txt`), and the
/// statement of origin says where the program comes from.
fn info() -> AboutInfo {
    let info = AboutInfo::new(brand::PRODUCT, format!("{}\n{}", tl!(brand::BLURB), tl!(brand::ORIGIN)), pdfcraft_engine::build_info::version())
        .built_with(format!(
            "{}\nRendering: hayro (bootstrap) · UI: egui · Icons: Lucide (ISC) · Fonts: Inter, JetBrains Mono, Dancing Script (OFL)",
            brand::COPYRIGHT
        ));
    let ours = pdfcraft_engine::links::LINKS.iter().map(|l| AboutLink::new(tl!(l.label).to_string(), l.url).icon(IconId::new(l.icon)));
    let upstream =
        AboutLink::new(tl!("Based on: github.com/storytold/pdfcraft").to_string(), pdfcraft_engine::links::UPSTREAM).icon(IconId::new("code-xml"));
    info.links(ours.chain(std::iter::once(upstream)))
}

impl PdfCraftApp {
    /// Opens the About window on `tab` (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self, tab: AboutTab) {
        crate::dialogs::host::open(self, HostedAbout::new(info(), crate::credits_data::credits()).tab(tab));
    }

    /// Opens the link the user activated in the About window, the way the `help.*` link commands do.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) else {
            return;
        };
        self.open_url(&url);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_community_links_keep_their_icons_and_destinations() {
        let info = super::info();
        assert_eq!(info.links.len(), pdfcraft_engine::links::LINKS.len() + 1, "our links, then the program this one is based on");
        for (shown, expected) in info.links.iter().zip(pdfcraft_engine::links::LINKS) {
            assert_eq!(shown.url, expected.url);
            assert_eq!(shown.icon, Some(craft::behavior::IconId::new(expected.icon)));
        }
        assert_eq!(info.links.last().map(|l| l.url.as_str()), Some(pdfcraft_engine::links::UPSTREAM));
    }

    #[test]
    fn about_names_us_and_states_the_origin() {
        let info = super::info();
        assert_eq!(info.app_name.as_str(), crate::brand::PRODUCT);
        let blurb = info.blurb.as_str();
        assert!(blurb.contains(crate::brand::ORIGIN), "{blurb}");
        assert!(!crate::brand::names_upstream(&blurb.replace(crate::brand::ORIGIN, "")), "{blurb}");
        assert!(info.mark.is_none() && info.part_of.is_none(), "no upstream mark or wordmark");
        assert!(info.links.iter().all(|l| !l.url.contains("getartcraft") && !l.url.contains("discord")));
    }
}
