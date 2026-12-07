//! The script reader's state and its pure logic: search, the section filter, the scrollbar's
//! geometry. No drawing and no terminal here; `app::reader` drives it, `ui::reader` draws it.

use crate::input::LineInput;
use crate::markup::Item;
use crate::ui::blocks::{Action, Doc, Head};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long a screen must stay still to count as read. A fling or a scrollbar drag passes pages
/// far faster, so landing somewhere by accident does not move the read mark (user report: "wenn ich im
/// Skript zu weit scrolle, denkt das Programm ich bin viel weiter als ich bin").
pub const DWELL: Duration = Duration::from_secs(4);

/// The view on screen and since when it has not moved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rest {
    pub top: usize,
    /// The last block on screen.
    pub bottom: usize,
    pub since: Instant,
}

/// The parsed script and the folder its figures are relative to.
pub struct Script {
    pub items: Vec<Item>,
    pub dir: PathBuf,
}

/// The rows of one text width, rendered once and reused until the width changes.
pub struct Cached {
    pub width: usize,
    /// The body height the figures were fitted to.
    pub view: usize,
    pub doc: Rc<Doc>,
    /// The plain text of each row (what search looks at).
    pub texts: Rc<Vec<String>>,
}

pub struct Reader {
    /// First visible row. Cells: the drawing clamps and re-anchors it.
    pub top: Cell<usize>,
    /// Text column width and body height of the last frame (defaults before the first one).
    pub width: Cell<usize>,
    pub view: Cell<usize>,
    pub cache: RefCell<Option<Cached>>,
    /// The clickable rows of the last frame (see `Hits::actions`).
    pub actions: RefCell<Vec<Action>>,
    pub search: Option<Search>,
    pub sections: Option<Sections>,
    /// The scrollbar thumb is held: cells between the pointer and the thumb's first cell.
    pub drag: Option<usize>,
    /// The furthest block (index into the script's items) that stayed on screen for [`DWELL`].
    pub seen: Cell<usize>,
    /// The view on screen now; it adds to `seen` once it has rested long enough.
    pub rest: Cell<Option<Rest>>,
    /// The read mark is held (see `app::read_mark`): the mark before the drag.
    pub mark_drag: Option<usize>,
    /// The mark before the last drag, for Strg+Z.
    pub mark_undo: Option<usize>,
}

impl Reader {
    pub fn new(top: usize) -> Self {
        Reader {
            top: Cell::new(top),
            width: Cell::new(MAX_WIDTH),
            view: Cell::new(DEFAULT_VIEW),
            cache: RefCell::new(None),
            actions: RefCell::new(Vec::new()),
            search: None,
            sections: None,
            drag: None,
            seen: Cell::new(0),
            rest: Cell::new(None),
            mark_drag: None,
            mark_undo: None,
        }
    }

    /// The view drawn at `now`: a view that moves away after resting [`DWELL`] counts as read.
    pub fn view_at(&self, top: usize, bottom: usize, now: Instant) {
        match self.rest.get() {
            Some(r) if r.top == top && r.bottom == bottom => self.settle(now),
            prev => {
                if prev.is_some() {
                    self.settle(now);
                }
                self.rest.set(Some(Rest { top, bottom, since: now }));
            }
        }
    }

    /// Counts the view on screen as read if it has rested long enough by `now`.
    pub fn settle(&self, now: Instant) {
        if let Some(r) = self.rest.get().filter(|r| now.saturating_duration_since(r.since) >= DWELL) {
            self.seen.set(self.seen.get().max(r.bottom));
        }
    }
}

/// Widest the text column gets.
pub const MAX_WIDTH: usize = 92;
const DEFAULT_VIEW: usize = 22;

/// Rows of `top .. top + view` that still fit: the largest `top`.
pub fn max_top(total: usize, view: usize) -> usize {
    total.saturating_sub(view)
}

/// Track cells coloured as read: `seen_row` of `total` rows on a track of `h` cells.
pub fn read_cells(seen_row: usize, total: usize, h: usize) -> usize {
    if total == 0 { 0 } else { (seen_row * h).div_ceil(total).min(h) }
}

/// The last row whose read mark ends in track cell `cell` (the inverse of [`read_cells`]).
pub fn row_of_cell(cell: usize, total: usize, h: usize) -> usize {
    ((cell + 1) * total).checked_div(h.max(1)).unwrap_or(0).min(total).saturating_sub(1)
}

/// How far down the text is, in percent.
pub fn percent(top: usize, max: usize) -> usize {
    (top.min(max) * 100 + max / 2).checked_div(max).unwrap_or(100)
}

// ---- search -------------------------------------------------------------------------------

pub struct Search {
    pub input: LineInput,
    /// Index of the current match.
    pub cur: usize,
    /// The row at the top when the field opened: typing looks for the first match at or after it.
    pub anchor: usize,
}

/// One hit: row, first char and number of chars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match {
    pub row: usize,
    pub start: usize,
    pub len: usize,
}

/// Smart case: a query without a capital ignores case, one with a capital is exact.
pub fn is_exact(query: &str) -> bool {
    query.chars().any(char::is_uppercase)
}

fn fold(c: char, exact: bool) -> char {
    if exact { c } else { c.to_lowercase().next().unwrap_or(c) }
}

/// Char positions of the non-overlapping hits of `query` in `text`.
pub fn find_in(text: &str, query: &str) -> Vec<(usize, usize)> {
    let exact = is_exact(query);
    let q: Vec<char> = query.chars().map(|c| fold(c, exact)).collect();
    if q.is_empty() {
        return vec![];
    }
    let t: Vec<char> = text.chars().map(|c| fold(c, exact)).collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push((i, q.len()));
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// All hits in the row texts. A hit that a line wrap cuts in two is not found.
pub fn find_all(texts: &[String], query: &str) -> Vec<Match> {
    texts.iter().enumerate().flat_map(|(row, t)| find_in(t, query).into_iter().map(move |(start, len)| Match { row, start, len })).collect()
}

/// The match to show first: the first at or after `anchor`, else the first of all.
pub fn first_from(matches: &[Match], anchor: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.iter().position(|m| m.row >= anchor).unwrap_or(0))
}

/// The next (or previous) match, wrapping at both ends.
pub fn step(cur: usize, n: usize, forward: bool) -> usize {
    if n == 0 {
        0
    } else if forward {
        (cur + 1) % n
    } else {
        (cur + n - 1) % n
    }
}

// ---- sections -----------------------------------------------------------------------------

pub struct Sections {
    pub filter: LineInput,
    /// Rows the overlay shows (kept by the drawing, for the page keys).
    pub view: Cell<usize>,
    /// Index into the filtered list.
    pub cursor: usize,
    /// First visible row of the overlay (kept by the drawing).
    pub scroll: Cell<usize>,
}

impl Sections {
    /// Opens on heading `current` (an index into `Doc::heads`).
    pub fn new(current: Option<usize>) -> Self {
        Sections { filter: LineInput::default(), view: Cell::new(8), cursor: current.unwrap_or(0), scroll: Cell::new(0) }
    }
}

/// Indices of the headings whose number and title contain `filter` (case-insensitive).
pub fn filter_heads(heads: &[Head], filter: &str) -> Vec<usize> {
    let q = filter.trim().to_lowercase();
    heads.iter().enumerate().filter(|(_, h)| q.is_empty() || format!("{} {}", h.num, h.title).to_lowercase().contains(&q)).map(|(i, _)| i).collect()
}

// ---- scrollbar ----------------------------------------------------------------------------

/// The thumb on a track of `track` cells: first cell and length. It is as long as the visible
/// share of the text (at least one cell).
pub fn thumb(top: usize, total: usize, view: usize, track: usize) -> (usize, usize) {
    if track == 0 {
        return (0, 0);
    }
    let total = total.max(1);
    let len = (view * track).div_ceil(total).clamp(1, track);
    let max = max_top(total, view);
    let start = (top.min(max) * (track - len) + max / 2).checked_div(max).unwrap_or(0);
    (start, len)
}

/// The `top` for a thumb whose first cell is `start`.
pub fn top_for(start: usize, total: usize, view: usize, track: usize) -> usize {
    let (_, len) = thumb(0, total, view, track);
    let room = track.saturating_sub(len);
    let max = max_top(total, view);
    (start.min(room) * max + room / 2).checked_div(room).unwrap_or(0)
}

/// Snaps `top` to a heading row (the rows of `#` and `##` headings) lying within `tol` rows.
pub fn snap(top: usize, heads: &[usize], tol: usize) -> usize {
    heads.iter().copied().filter(|&h| h.abs_diff(top) <= tol).min_by_key(|&h| h.abs_diff(top)).unwrap_or(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(num: &str, title: &str) -> Head {
        Head { level: 2, num: num.into(), title: title.into(), page: 1, row: 0, block: 0 }
    }

    #[test]
    fn lower_case_queries_ignore_case_and_a_capital_makes_it_exact() {
        assert_eq!(find_in("Die Haupt-Funktion MAIN main", "main"), vec![(19, 4), (24, 4)]);
        assert_eq!(find_in("Die Haupt-Funktion MAIN main", "Main"), vec![]);
        assert_eq!(find_in("Die Haupt-Funktion MAIN main", "MAIN"), vec![(19, 4)]);
        assert!(is_exact("aB") && !is_exact("ab"));
        assert_eq!(find_in("Äpfel äpfel", "äpfel"), vec![(0, 5), (6, 5)], "umlauts fold too");
    }

    #[test]
    fn hits_do_not_overlap_and_an_empty_query_finds_nothing() {
        assert_eq!(find_in("aaaa", "aa"), vec![(0, 2), (2, 2)]);
        assert_eq!(find_in("abc", ""), vec![]);
        assert_eq!(find_in("ab", "abc"), vec![]);
    }

    #[test]
    fn matches_are_per_row_and_a_wrapped_hit_is_lost() {
        let rows: Vec<String> = ["int main", "und main", "ma", "in"].iter().map(|s| s.to_string()).collect();
        let m = find_all(&rows, "main");
        assert_eq!(m, vec![Match { row: 0, start: 4, len: 4 }, Match { row: 1, start: 4, len: 4 }]);
    }

    #[test]
    fn the_first_match_is_at_or_after_the_anchor_and_wraps() {
        let m: Vec<Match> = [2, 5, 9].iter().map(|&row| Match { row, start: 0, len: 1 }).collect();
        assert_eq!(first_from(&m, 0), Some(0));
        assert_eq!(first_from(&m, 3), Some(1));
        assert_eq!(first_from(&m, 9), Some(2));
        assert_eq!(first_from(&m, 10), Some(0), "nothing after: back to the first");
        assert_eq!(first_from(&[], 0), None);
        assert_eq!((step(2, 3, true), step(0, 3, false), step(1, 3, true), step(1, 3, false)), (0, 2, 2, 0));
        assert_eq!(step(0, 0, true), 0);
    }

    #[test]
    fn the_section_filter_matches_number_and_title_in_any_case() {
        let heads = [head("4.5", "Die Haupt-Funktion main"), head("4.6", "Funktion printf"), head("", "Einleitung")];
        assert_eq!(filter_heads(&heads, ""), vec![0, 1, 2]);
        assert_eq!(filter_heads(&heads, "FUNKTION"), vec![0, 1]);
        assert_eq!(filter_heads(&heads, "4.6"), vec![1]);
        assert_eq!(filter_heads(&heads, "  einl "), vec![2]);
        assert_eq!(filter_heads(&heads, "zzz"), Vec::<usize>::new());
    }

    #[test]
    fn the_thumb_is_proportional_and_reaches_both_ends() {
        assert_eq!(thumb(0, 100, 20, 20), (0, 4));
        assert_eq!(thumb(80, 100, 20, 20), (16, 4), "at the bottom the thumb touches the end");
        assert_eq!(thumb(40, 100, 20, 20), (8, 4));
        assert_eq!(thumb(0, 10, 20, 20), (0, 20), "everything fits: the thumb fills the track");
        assert_eq!(thumb(0, 1000, 20, 10).1, 1, "at least one cell");
        assert_eq!(thumb(0, 10, 10, 0), (0, 0));
    }

    #[test]
    fn dragging_the_thumb_maps_back_to_rows() {
        assert_eq!(top_for(0, 100, 20, 20), 0);
        assert_eq!(top_for(16, 100, 20, 20), 80);
        assert_eq!(top_for(8, 100, 20, 20), 40);
        assert_eq!(top_for(99, 100, 20, 20), 80, "clamped");
        assert_eq!(top_for(3, 10, 20, 20), 0);
        for top in [0, 13, 40, 77, 80] {
            let (s, _) = thumb(top, 100, 20, 20);
            assert!(top_for(s, 100, 20, 20).abs_diff(top) <= 3, "{top}");
        }
    }

    #[test]
    fn a_heading_within_a_cell_wins_the_detent() {
        assert_eq!(snap(47, &[10, 50, 90], 5), 50);
        assert_eq!(snap(47, &[10, 50, 90], 2), 47);
        assert_eq!(snap(48, &[46, 51], 5), 46, "the nearer one");
        assert_eq!(snap(5, &[], 5), 5);
    }

    #[test]
    fn percent_is_top_over_max() {
        assert_eq!((percent(0, 100), percent(34, 100), percent(100, 100), percent(7, 0)), (0, 34, 100, 100));
    }
}
