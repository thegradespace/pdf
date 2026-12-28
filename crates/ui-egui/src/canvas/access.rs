//! The text of the pages on screen for a screen reader (VoiceOver, Narrator, Orca): each block of lines of a page's
//! text layer is a paragraph, under a page of its own. A page whose text has not been read yet, or has none (a scan), says
//! so.

use craft::pages::ui::PlacedPage;
use craft::pages::ui::access::{AccessBuilder, AccessDescriber, AccessNode, AccessPosition, BlockRole};
use egui::{Rect, pos2};

use super::selection::AppText;
use super::{Arc, HashMap, PageText};

/// Describes a document's pages from the text layers its view has read.
pub(super) struct PageDescriber {
    texts: HashMap<usize, Arc<PageText>>,
    failed: Vec<usize>,
    rotation: i32,
    sizes: Vec<(f32, f32)>,
    page_count: usize,
}

impl PageDescriber {
    /// `reading` is whether a screen reader is on; without one nothing is gathered.
    pub(super) fn new(session: &super::PageSession, rotation: impl Into<i32>, sizes: &[(f32, f32)], page_count: usize, reading: bool) -> Self {
        Self {
            texts: if reading { session.texts.clone() } else { HashMap::new() },
            failed: session.text_failed.iter().copied().collect(),
            rotation: rotation.into(),
            sizes: sizes.to_vec(),
            page_count,
        }
    }

    /// One line of text saying what a page is or why it has no text.
    fn say(out: &mut AccessBuilder, page: &PlacedPage, role: BlockRole, text: &str) -> Option<AccessNode> {
        let at = out.block(None, role)?;
        let top = Rect::from_min_max(page.rect.min, pos2(page.rect.max.x, page.rect.min.y + 1.0));
        out.line(at, &format!("{text}\n"), &[(page.rect.min.x, 0.0)], top)
    }

    fn page(&self, page: &PlacedPage, out: &mut AccessBuilder) -> Option<()> {
        let heading = tl!("Page {n} of {count}").replace("{n}", &(page.page + 1).to_string()).replace("{count}", &self.page_count.to_string());
        Self::say(out, page, BlockRole::Heading(1), &heading)?;
        let Some(text) = self.texts.get(&page.page) else {
            if self.failed.contains(&page.page) {
                Self::say(out, page, BlockRole::Paragraph, tl!("The text of this page could not be read."))?;
            }
            return Some(());
        };
        if text.glyphs.is_empty() {
            Self::say(out, page, BlockRole::Paragraph, tl!("This page has no text to read. If it is a scan, use Recognize Text."))?;
            return Some(());
        }
        let layer = AppText::new(text, self.rotation, self.sizes.get(page.page).copied().unwrap_or_default());
        let mut block: Option<(AccessNode, [f32; 4])> = None;
        for line in lines(text) {
            let area = bounds(text, line.clone());
            let under = match block {
                Some((node, above)) if joins(above, area) => node,
                _ => out.block(None, BlockRole::Paragraph)?,
            };
            block = Some((under, area));
            let screen = |rect: [f32; 4]| {
                let r = layer.shown(rect);
                Rect::from_two_pos(page.to_screen(r.origin()), page.to_screen((r.x1, r.y1).into()))
            };
            let (mut words, mut chars) = (String::new(), Vec::new());
            for i in line {
                let Some(glyph) = text.glyphs.get(i) else { break };
                let at = screen(glyph.rect);
                if text.space_before.get(i) == Some(&true) && !words.is_empty() {
                    words.push(' ');
                    chars.push((at.min.x, 0.0));
                }
                let count = glyph.text.chars().count().max(1) as f32;
                for (k, c) in glyph.text.chars().enumerate() {
                    words.push(c);
                    chars.push((at.min.x + at.width() * k as f32 / count, at.width() / count));
                }
            }
            words.push('\n');
            let area = screen(area);
            chars.push((area.max.x, 0.0));
            out.line(under, &words, &chars, area)?;
        }
        Some(())
    }
}

impl AccessDescriber for PageDescriber {
    fn describe(&self, placed: &[PlacedPage], out: &mut AccessBuilder) {
        for page in placed {
            if self.page(page, out).is_none() {
                return;
            }
        }
    }

    fn selection(&self) -> Option<(AccessPosition, AccessPosition)> {
        None
    }
}

/// The glyphs of each line, in reading order.
fn lines(text: &PageText) -> Vec<std::ops::Range<usize>> {
    let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
    for i in 0..text.glyphs.len() {
        match lines.last_mut() {
            Some(line) if text.line_of.get(line.start) == text.line_of.get(i) => line.end = i + 1,
            _ => lines.push(i..i + 1),
        }
    }
    lines
}

fn bounds(text: &PageText, line: std::ops::Range<usize>) -> [f32; 4] {
    text.glyphs[line].iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, g| {
        [b[0].min(g.rect[0]), b[1].min(g.rect[1]), b[2].max(g.rect[2]), b[3].max(g.rect[3])]
    })
}

/// Whether a line belongs to the paragraph of the line above it: right below it, about as tall, and over some of the
/// same width.
fn joins(above: [f32; 4], line: [f32; 4]) -> bool {
    let (tall, height) = (above[3] - above[1], line[3] - line[1]);
    let gap = line[1] - above[3];
    let near = gap < tall.min(height) * 0.7 && line[1] > above[1];
    near && (tall - height).abs() < tall.max(height) * 0.3 && line[0] < above[2] && above[0] < line[2]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_close_together_are_one_paragraph() {
        let line = |top: f32| [72.0, top, 300.0, top + 12.0];
        assert!(joins(line(100.0), line(115.0)));
        assert!(!joins(line(100.0), line(130.0)), "a blank line between");
        assert!(!joins(line(100.0), [320.0, 115.0, 500.0, 127.0]), "another column");
        assert!(!joins(line(100.0), [72.0, 115.0, 300.0, 139.0]), "a heading's size");
        assert!(!joins(line(600.0), line(100.0)), "the top of the next column");
    }
}
