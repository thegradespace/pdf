//! Tables whose grid the page draws: the ruled lines give the rows and columns, whatever the
//! text in them lines up on. Numbers set to the right of narrow columns share no left edge, so
//! the text alone ([`crate::layout::tables`]) reads such a table wrongly.

use crate::layout::{Block, Cell, MAX_COLS, RULE_THICK, Table};

/// Pages with more rules than this are read from their text alone, so finding which rules meet
/// (each against each) stays quick.
const MAX_GRID_RULES: usize = 4096;
/// The most rows of one grid.
const MAX_ROWS: usize = 2000;

/// The rules that meet one another, as one drawing.
struct Drawing {
    vertical: Vec<[f64; 4]>,
    horizontal: Vec<[f64; 4]>,
}

fn meet(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] + RULE_THICK && b[0] <= a[2] + RULE_THICK && a[1] <= b[3] + RULE_THICK && b[1] <= a[3] + RULE_THICK
}

/// The rules in groups that meet, directly or through others.
fn drawings(rules: &[[f64; 4]]) -> Vec<Drawing> {
    let upright = |r: &[f64; 4]| r[2] - r[0] <= RULE_THICK && r[3] - r[1] > RULE_THICK;
    let level = |r: &[f64; 4]| r[3] - r[1] <= RULE_THICK && r[2] - r[0] > RULE_THICK;
    let mut left: Vec<[f64; 4]> = rules.iter().copied().filter(|r| r.iter().all(|v| v.is_finite()) && (upright(r) || level(r))).collect();
    if left.len() > MAX_GRID_RULES {
        return Vec::new();
    }
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut at = 0;
        while let Some(rule) = group.get(at).copied() {
            at += 1;
            let (near, far): (Vec<[f64; 4]>, Vec<[f64; 4]>) = left.into_iter().partition(|r| meet(&rule, r));
            group.extend(near);
            left = far;
        }
        let (vertical, horizontal) = group.into_iter().partition(upright);
        out.push(Drawing { vertical, horizontal });
    }
    out
}

/// The places of `rules` along an axis, in ascending order, those a double line apart as one.
fn places(rules: &[[f64; 4]], axis: usize) -> Vec<f64> {
    let mut at: Vec<f64> = rules.iter().map(|r| (r[axis] + r[axis + 2]) / 2.0).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|b, a| *b - *a <= RULE_THICK);
    at
}

/// `inner` places with the ends of the drawing (`from`..`to`) added where no rule stands there: a
/// table without side borders is open, but its lines still say how far it goes. Returns whether
/// each end had a rule.
fn with_ends(mut inner: Vec<f64>, from: f64, to: f64) -> (Vec<f64>, [bool; 2]) {
    let ruled = [inner.first().is_some_and(|v| *v - from <= RULE_THICK), inner.last().is_some_and(|v| to - *v <= RULE_THICK)];
    if !ruled[0] {
        inner.insert(0, from);
    }
    if !ruled[1] {
        inner.push(to);
    }
    (inner, ruled)
}

/// The index of the gap between `places` that holds `v`.
fn gap(places: &[f64], v: f64) -> Option<usize> {
    let k = places.partition_point(|p| *p <= v);
    (k > 0 && k < places.len()).then(|| k - 1)
}

/// The tables whose grid `rules` draw, top to bottom, marking the blocks they take in `consumed`.
pub(crate) fn ruled_tables(blocks: &[Block], rules: &[[f64; 4]], consumed: &mut [bool]) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    for d in drawings(rules) {
        if let Some((table, taken)) = table(blocks, &d, consumed) {
            for i in taken {
                if let Some(c) = consumed.get_mut(i) {
                    *c = true;
                }
            }
            out.push(table);
        }
    }
    out.sort_by(|a, b| b.rect[3].total_cmp(&a.rect[3]).then(a.rect[0].total_cmp(&b.rect[0])));
    out
}

/// The table `d` draws and the blocks in it; `None` when it is no table: a frame, a chart's grid
/// with few labels in it, or lines the text runs across.
fn table(blocks: &[Block], d: &Drawing, consumed: &[bool]) -> Option<(Table, Vec<usize>)> {
    let ends =
        |rules: &[[f64; 4]], axis: usize| rules.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), r| (a.min(r[axis]), b.max(r[axis + 2])));
    if d.vertical.is_empty() || d.horizontal.is_empty() {
        return None;
    }
    let (across, down) = (ends(&d.horizontal, 0), ends(&d.vertical, 1));
    let (xs, [left, right]) = with_ends(places(&d.vertical, 0), across.0, across.1);
    let (ys, [bottom, top]) = with_ends(places(&d.horizontal, 1), down.0, down.1);
    let (ncols, nrows) = (xs.len().checked_sub(1)?, ys.len().checked_sub(1)?);
    if !(2..=MAX_COLS).contains(&ncols) || !(2..=MAX_ROWS).contains(&nrows) {
        return None;
    }
    let (x0, x1, y0, y1) = (*xs.first()?, *xs.last()?, *ys.first()?, *ys.last()?);
    // Whether a rule stands at `at` beside `mid`, so that the grid isn't merged there.
    let stands = |rules: &[[f64; 4]], axis: usize, at: f64, mid: f64| {
        let other = 1 - axis;
        rules
            .iter()
            .any(|r| ((r[axis] + r[axis + 2]) / 2.0 - at).abs() <= RULE_THICK && r[other] - RULE_THICK <= mid && mid <= r[other + 2] + RULE_THICK)
    };
    // Each block's cell: its row from the top, its first column and how many it covers.
    let mut cells: Vec<Vec<(usize, usize, Vec<usize>)>> = vec![Vec::new(); nrows];
    let mut taken = Vec::new();
    for (i, b) in blocks.iter().enumerate() {
        let (cx, cy) = ((b.rect[0] + b.rect[2]) / 2.0, (b.rect[1] + b.rect[3]) / 2.0);
        if cx <= x0 || cx >= x1 || cy <= y0 || cy >= y1 || b.text.trim().is_empty() {
            continue;
        }
        if consumed.get(i).copied().unwrap_or(false) || b.rotation.abs() > 0.1 {
            return None;
        }
        let (mut from, mut row) = (gap(&xs, cx)?, gap(&ys, cy)?);
        let mut to = from + 1;
        while from > 0 && !stands(&d.vertical, 0, *xs.get(from)?, cy) {
            from -= 1;
        }
        while to < ncols && !stands(&d.vertical, 0, *xs.get(to)?, cy) {
            to += 1;
        }
        // A cell merged down over rows keeps its text in the first of them.
        let mut lowest = row;
        while lowest > 0 && !stands(&d.horizontal, 1, *ys.get(lowest)?, cx) {
            lowest -= 1;
        }
        while row + 1 < nrows && !stands(&d.horizontal, 1, *ys.get(row + 1)?, cx) {
            row += 1;
        }
        let slack = b.size.max(4.0);
        if b.rect[0] < xs.get(from)? - slack
            || b.rect[2] > xs.get(to)? + slack
            || b.rect[1] < ys.get(lowest)? - slack
            || b.rect[3] > ys.get(row + 1)? + slack
        {
            return None;
        }
        taken.push(i);
        let line = cells.get_mut(nrows - 1 - row)?;
        match line.iter_mut().find(|c| c.0 < to && from < c.1) {
            Some(cell) => cell.2.push(i),
            None => line.push((from, to, vec![i])),
        }
    }
    let filled: usize = cells.iter().map(Vec::len).sum();
    if filled < 2 || filled.saturating_mul(4) < ncols.saturating_mul(nrows) || !cells.iter().any(|row| row.len() >= 2) {
        return None;
    }
    let rows = cells.into_iter().map(|row| cells_of(blocks, row, ncols)).collect();
    let cols = xs.iter().copied().take(ncols).collect();
    Some((Table { rect: [x0, y0, x1, y1], cols, rows, ruled: Some([top, left, bottom, right]) }, taken))
}

/// One row's cells, left to right, the empty ones included.
fn cells_of(blocks: &[Block], mut row: Vec<(usize, usize, Vec<usize>)>, ncols: usize) -> Vec<Cell> {
    row.sort_by_key(|c| c.0);
    let empty = || Cell { text: String::new(), size: 11.0, bold: false, italic: false, color: [0.0; 3], span: 1 };
    let mut out = Vec::new();
    let mut column = 0usize;
    for (from, to, members) in row {
        out.extend((column..from).map(|_| empty()));
        let mut members: Vec<&Block> = members.into_iter().filter_map(|i| blocks.get(i)).collect();
        // Line by line: blocks whose middles are within half a line of each other are side by side.
        members.sort_by(|a, b| b.rect[3].total_cmp(&a.rect[3]));
        let mut lines: Vec<Vec<&Block>> = Vec::new();
        for b in members {
            let mid = |b: &Block| (b.rect[1] + b.rect[3]) / 2.0;
            match lines.last_mut().filter(|l| l.first().is_some_and(|f| (mid(f) - mid(b)).abs() < f.size.min(b.size) / 2.0)) {
                Some(line) => line.push(b),
                None => lines.push(vec![b]),
            }
        }
        for line in &mut lines {
            line.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
        }
        let text = lines.iter().flatten().map(|b| b.text.trim()).collect::<Vec<_>>().join(" ");
        let first = lines.first().and_then(|l| l.first());
        out.push(first.map_or_else(empty, |b| Cell {
            text,
            size: b.size,
            bold: b.bold,
            italic: b.italic,
            color: b.color,
            span: to.saturating_sub(from).max(1),
        }));
        column = to;
    }
    out.extend((column..ncols).map(|_| empty()));
    out
}
