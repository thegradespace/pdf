//! A page's ruled lines: the horizontal and vertical strokes (and thin filled bars) its content
//! draws, so exports can tell a ruled table from text that merely lines up (#5149).

use pdfcraft_content::Matrix;
use pdfcraft_cos::Document;

use crate::EditError;

/// How deep `q` may nest (deeper saves are not tracked).
const MAX_SAVES: usize = 64;

/// At most this many rules are returned, and a path keeps at most this many segments, so a
/// hostile page stays bounded.
pub const MAX_RULES: usize = 4096;

/// A segment whose ends differ by at most this much across its run (points) is horizontal or
/// vertical; a filled rectangle at most this thick is a bar drawn as a rule.
const THIN: f64 = 2.0;

/// The page's ruled lines, each as its box `[x0, y0, x1, y1]` in default user space (`x0 <= x1`,
/// `y0 <= y1`; a stroke has zero thickness): horizontal and vertical straight segments of stroked
/// paths (rectangle edges included) and filled rectangles at most two points thick. Curves,
/// slanted lines and paths that are only clipped are left out, and so are the contents of forms.
/// At most [`MAX_RULES`] rules, in content order.
pub fn page_rules(doc: &Document, page: usize) -> Result<Vec<[f64; 4]>, EditError> {
    let pages = pdfcraft_model::pages(doc);
    let p = pages.get(page).ok_or(EditError::NoSuchPage(page))?;
    let streams = crate::text::content_streams(doc, &p.dict)?;
    // Unread content can change the graphics state used by every later stream.
    if streams.iter().any(|stream| stream.read != crate::text::Read::Whole) {
        return Err(EditError::Invalid("page content could not be completely decoded; cannot extract its ruled lines safely".into()));
    }
    let pieces = crate::text::joined(&streams);
    let ops = pieces.parse().ops;

    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut ctm = Matrix::IDENTITY;
    let mut saved: Vec<Matrix> = Vec::new();
    let mut lost_saves = 0usize;
    // The current path in page space: its straight segments, its rectangles, the current point
    // and where the current subpath started.
    let mut segments: Vec<[(f64, f64); 2]> = Vec::new();
    let mut rects: Vec<[(f64, f64); 4]> = Vec::new();
    let mut at: Option<(f64, f64)> = None;
    let mut start: Option<(f64, f64)> = None;
    for op in &ops {
        if out.len() >= MAX_RULES {
            break;
        }
        match op.op.as_slice() {
            b"q" => {
                if saved.len() < MAX_SAVES {
                    saved.push(ctm);
                } else {
                    lost_saves = lost_saves.saturating_add(1);
                }
            }
            b"Q" => {
                if lost_saves > 0 {
                    lost_saves -= 1;
                } else if let Some(m) = saved.pop() {
                    ctm = m;
                }
            }
            b"cm" => {
                if let Some(m) = Matrix::from_operands(&op.operands) {
                    ctm = m.then(&ctm);
                }
            }
            b"m" => {
                let p = op.nums::<2>().map(|[x, y]| ctm.apply(x, y));
                (at, start) = (p, p);
            }
            b"l" => {
                let p = op.nums::<2>().map(|[x, y]| ctm.apply(x, y));
                if let (Some(a), Some(b)) = (at, p)
                    && segments.len() < MAX_RULES
                {
                    segments.push([a, b]);
                }
                at = p;
            }
            b"c" => at = op.nums::<6>().map(|[.., x, y]| ctm.apply(x, y)),
            b"v" | b"y" => at = op.nums::<4>().map(|[.., x, y]| ctm.apply(x, y)),
            b"h" => {
                if let (Some(a), Some(b)) = (at, start)
                    && segments.len() < MAX_RULES
                {
                    segments.push([a, b]);
                }
                at = start;
            }
            b"re" => {
                if let Some([x, y, w, h]) = op.nums::<4>() {
                    let q = [ctm.apply(x, y), ctm.apply(x + w, y), ctm.apply(x + w, y + h), ctm.apply(x, y + h)];
                    if rects.len() < MAX_RULES {
                        rects.push(q);
                    }
                    (at, start) = (Some(q[0]), Some(q[0]));
                }
            }
            b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                let closes = matches!(op.op.as_slice(), b"s" | b"b" | b"b*");
                if closes && let (Some(a), Some(b)) = (at, start) {
                    segments.push([a, b]);
                }
                let edges = rects.iter().flat_map(|q| [[q[0], q[1]], [q[1], q[2]], [q[2], q[3]], [q[3], q[0]]]);
                out.extend(segments.iter().copied().chain(edges).filter_map(axis_aligned));
                (segments, rects, at, start) = (Vec::new(), Vec::new(), None, None);
            }
            b"f" | b"F" | b"f*" => {
                out.extend(rects.iter().filter_map(thin_bar));
                (segments, rects, at, start) = (Vec::new(), Vec::new(), None, None);
            }
            b"n" => (segments, rects, at, start) = (Vec::new(), Vec::new(), None, None),
            _ => {}
        }
    }
    out.truncate(MAX_RULES);
    Ok(out)
}

/// The box of a horizontal or vertical segment, or `None` for a slanted, tiny or non-finite one.
fn axis_aligned([a, b]: [(f64, f64); 2]) -> Option<[f64; 4]> {
    let r = [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)];
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    (r.iter().all(|v| v.is_finite()) && w.min(h) <= THIN && w.max(h) > THIN).then_some(r)
}

/// The box of a filled rectangle drawn as a rule: upright, at most [`THIN`] thick and longer than that.
fn thin_bar(q: &[(f64, f64); 4]) -> Option<[f64; 4]> {
    let upright = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() <= 0.01 || (a.1 - b.1).abs() <= 0.01;
    if !(upright(q[0], q[1]) && upright(q[1], q[2])) {
        return None;
    }
    let xs = q.map(|p| p.0);
    let ys = q.map(|p| p.1);
    let r = [
        xs.iter().copied().fold(f64::INFINITY, f64::min),
        ys.iter().copied().fold(f64::INFINITY, f64::min),
        xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ];
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    (r.iter().all(|v| v.is_finite()) && w.min(h) <= THIN && w.max(h) > THIN).then_some(r)
}

/// How near two rules (points) count as meeting.
const TOUCH: f64 = 3.0;

/// The rules of a page that draw boxes or grids: each meets one of the other direction. An
/// underline or a rule between two paragraphs meets none, so it is left out.
#[derive(Default)]
pub(crate) struct GridRules {
    vertical: Vec<[f64; 4]>,
    horizontal: Vec<[f64; 4]>,
}

/// The ruled box round a text: the places of its left, bottom, right and top rules, as whole points.
pub(crate) type RuledBox = [Option<i64>; 4];

impl GridRules {
    pub(crate) fn of(rules: &[[f64; 4]]) -> Self {
        let long = |from: f64, to: f64| to - from > TOUCH;
        let vertical: Vec<[f64; 4]> = rules.iter().copied().filter(|r| r[2] - r[0] <= TOUCH && long(r[1], r[3])).collect();
        let horizontal: Vec<[f64; 4]> = rules.iter().copied().filter(|r| r[3] - r[1] <= TOUCH && long(r[0], r[2])).collect();
        let meet = |a: &[f64; 4], b: &[f64; 4]| a[0] <= b[2] + TOUCH && b[0] <= a[2] + TOUCH && a[1] <= b[3] + TOUCH && b[1] <= a[3] + TOUCH;
        Self {
            vertical: vertical.iter().copied().filter(|v| horizontal.iter().any(|h| meet(v, h))).collect(),
            horizontal: horizontal.iter().copied().filter(|h| vertical.iter().any(|v| meet(v, h))).collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.vertical.is_empty()
    }

    /// Does a rule stand between the box `a` and the box `b` beside it (or, on a turned page,
    /// above or below it)?
    pub(crate) fn part(&self, a: &[f64; 4], b: &[f64; 4]) -> bool {
        // `along` is the axis the boxes follow each other on.
        let between = |rules: &[[f64; 4]], along: usize| {
            let across = 1 - along;
            let (first, next) = if a[along] <= b[along] { (a, b) } else { (b, a) };
            let (from, to) = (first[along + 2] - 1.0, next[along] + 1.0);
            let mid = (a[across].max(b[across]) + a[across + 2].min(b[across + 2])) / 2.0;
            from <= to
                && rules.iter().any(|r| {
                    let at = (r[along] + r[along + 2]) / 2.0;
                    from <= at && at <= to && r[across] <= mid && mid <= r[across + 2]
                })
        };
        between(&self.vertical, 0) || between(&self.horizontal, 1)
    }

    /// The ruled box the middle of `rect` lies in: the nearest rules round it, at least one
    /// upright and one level. `None` for text that isn't in one.
    pub(crate) fn box_of(&self, rect: &[f64; 4]) -> Option<RuledBox> {
        let mid = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
        let nearest = |rules: &[[f64; 4]], along: usize| {
            let across = 1 - along;
            let (mut before, mut after) = (None::<f64>, None::<f64>);
            for r in rules.iter().filter(|r| r[across] - TOUCH <= mid[across] && mid[across] <= r[across + 2] + TOUCH) {
                let at = (r[along] + r[along + 2]) / 2.0;
                if at <= mid[along] {
                    before = Some(before.map_or(at, |b| b.max(at)));
                } else {
                    after = Some(after.map_or(at, |b| b.min(at)));
                }
            }
            [before, after].map(|at| at.map(|at| at.round() as i64))
        };
        let ([left, right], [bottom, top]) = (nearest(&self.vertical, 0), nearest(&self.horizontal, 1));
        ((left.is_some() || right.is_some()) && (bottom.is_some() || top.is_some())).then_some([left, bottom, right, top])
    }
}
