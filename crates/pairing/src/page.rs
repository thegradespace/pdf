//! The tablet's page: one HTML file with its own styles and script, the app's setup written into
//! it, and nothing loaded from anywhere else.

use serde_json::json;

use crate::{MAX_POINTS_PER_STROKE, MAX_STROKES, PadSetup};

const TEMPLATE: &str = include_str!("page.html");

/// A pairing's page, ready but for the nonce each response gets.
pub(crate) struct Page {
    html: String,
}

impl Page {
    pub(crate) fn new(setup: &PadSetup) -> Page {
        let w = &setup.words;
        let config = json!({
            "groups": setup.groups.iter().map(|(label, chars)| json!({"label": label, "chars": chars.iter().map(char::to_string).collect::<Vec<_>>()})).collect::<Vec<_>>(),
            "aspect": setup.aspect,
            "baseline": setup.baseline,
            "pen": setup.pen,
            "maxStrokes": MAX_STROKES,
            "maxPoints": MAX_POINTS_PER_STROKE,
            "maxTotal": crate::body::MAX_TOTAL_POINTS,
            "words": {
                "brand": w.brand, "title": w.title, "write": w.write, "hint": w.hint, "hint_turned": w.hint_turned,
                "rotate_title": w.rotate_title, "rotate_note": w.rotate_note, "rotate_anyway": w.rotate_anyway, "clear": w.clear, "undo": w.undo,
                "send": w.send, "sending": w.sending, "saved": w.saved, "not_saved": w.not_saved, "full": w.full, "pad": w.pad,
            },
        });
        let html = TEMPLATE.replace("__TITLE__", &escape_html(&w.title)).replace("__CONFIG__", &script_safe(&config.to_string()));
        Page { html }
    }

    /// The page with `nonce` on its style and scripts.
    pub(crate) fn render(&self, nonce: &str) -> String {
        self.html.replace("__NONCE__", nonce)
    }
}

/// The page's Content Security Policy: its own inline style and scripts (by nonce), requests to
/// itself only, and nothing else from anywhere.
pub(crate) fn policy(nonce: &str) -> String {
    format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; img-src 'none'; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// JSON that cannot end the `<script>` element it sits in.
fn script_safe(json: &str) -> String {
    json.replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Words;

    fn setup() -> PadSetup {
        let words = Words { title: "</script><b>\"x\"".into(), ..Words::default() };
        PadSetup {
            groups: vec![("Signature".into(), vec!['s']), ("<Initials>".into(), vec!['i'])],
            aspect: 460.0 / 150.0,
            baseline: 0.72,
            pen: 0.02,
            words,
        }
    }

    #[test]
    fn the_page_is_self_contained_and_cannot_be_broken_out_of() {
        let html = Page::new(&setup()).render("n0nce");
        assert!(!html.contains("__"), "every placeholder is filled");
        assert_eq!(html.matches("</script>").count(), 2, "the words cannot close a script element");
        assert!(html.contains("<title>&lt;/script&gt;&lt;b&gt;&quot;x&quot;</title>"));
        assert!(!html.contains("http://") && !html.contains("https://"), "nothing is loaded from elsewhere");
        assert!(!html.contains("src=") && !html.contains("href="), "no external files");
        assert_eq!(html.matches("nonce=\"n0nce\"").count(), 3);
        assert!(policy("n0nce").contains("default-src 'none'"));
    }

    #[test]
    fn the_page_signs_one_thing_at_a_time_and_sends_only_when_asked() {
        let html = Page::new(&setup()).render("n0nce");
        assert!(html.contains(r#"$("send").addEventListener("click""#), "the drawing goes when Send is tapped");
        assert!(!html.contains("leave()"), "changing between signature and initials sends nothing");
        assert!(html.contains(r#""undo":"Undo stroke""#), "the pad has Undo stroke");
        assert!(html.contains(r#""aspect":3.06"#), "the pad has the computer's shape: {html}");
        assert!(html.contains("prefers-color-scheme: dark"), "the page follows the phone's dark mode");
        assert!(html.contains(r#""rotate_title":"Turn your phone sideways to sign (top to the left)""#), "an upright phone is asked to turn first");
    }
}
