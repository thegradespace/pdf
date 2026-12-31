//! What an attached file says, read for [`crate::elsewhere`]: the text of a plain text file, or
//! the document in an attached PDF. The bounds are the proof's own ([`super::limits`]).

use std::sync::Arc;

use pdfcraft_cos::{Dict, Document, Stream};

use super::extract::extract_page;
use super::util::{Ctx, decode_text, find};

/// An attached file, as far as it can be searched.
pub(crate) enum Attached {
    /// Plain text. `whole` is false when part of what it says may be spelled in a way a text
    /// search misses (the escapes of RTF, the encoded parts of a mail message).
    Text { text: String, whole: bool },
    /// A PDF that opened.
    Pdf(Box<Document>),
    /// Anything else (a picture, an archive, an Office file, a damaged or locked PDF).
    Unreadable,
}

/// Reads attached files, with one allowance for all of them.
pub(crate) struct Reader(Ctx);

impl Reader {
    pub(crate) fn new() -> Self {
        Self(Ctx::new(std::collections::HashSet::new()))
    }

    /// The attached file `s` of `doc`.
    pub(crate) fn read(&self, doc: &Document, s: &Stream) -> Attached {
        let Ok(payload) = self.0.decode(doc, s) else { return Attached::Unreadable };
        if find(payload.get(..1024).unwrap_or(&payload), b"%PDF-") {
            return match Document::open(Arc::new(payload)) {
                Ok(inner) => Attached::Pdf(Box::new(inner)),
                Err(_) => Attached::Unreadable,
            };
        }
        match plain_text(&payload) {
            Some(text) => {
                let whole = !text.starts_with("{\\rtf") && !text.contains("Content-Transfer-Encoding:");
                Attached::Text { text, whole }
            }
            None => Attached::Unreadable,
        }
    }

    /// The text a page of `doc` shows, its comments' appearances included; `None` when it can't
    /// be read, or draws text whose characters aren't known.
    pub(crate) fn page_text(&self, doc: &Document, page: &Dict) -> Option<String> {
        extract_page(doc, page, &self.0, &[]).ok().filter(|e| e.undecodable_ops == 0).map(|e| e.text)
    }
}

/// `bytes` as text: UTF-16 behind its mark, UTF-8, or one byte a character. `None` when they
/// hold control characters no text file does.
fn plain_text(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xFE, 0xFF]) || bytes.starts_with(&[0xFF, 0xFE]) {
        return Some(decode_text(bytes));
    }
    if bytes.iter().any(|b| *b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B)) {
        return None;
    }
    Some(match std::str::from_utf8(bytes) {
        Ok(text) => text.trim_start_matches('\u{FEFF}').to_string(),
        Err(_) => bytes.iter().copied().map(char::from).collect(),
    })
}
