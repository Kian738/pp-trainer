//! The list of all examples (Strg+L): rows grouped by chapter, one cursor that only stops on
//! examples, and the words for each row's state. Pure: the app fills in the items.

use crate::schedule::Card;
use crate::ui::relative;
use chrono::NaiveDate;
use std::cell::Cell;

/// One example as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Index into the app's examples.
    pub idx: usize,
    pub chapter: u32,
    pub name: String,
    pub label: String,
    /// "neu", "fällig", "nochmal · in 3 Tagen", "gewusst".
    pub state: String,
    /// "Vorhersagen" or "Schreiben".
    pub mode: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Chapter(u32),
    Item(Item),
}

/// The list as it is on screen: the rows, the cursor (a row index that is always an item),
/// and the first visible row. `view` and `top` are written by the frame that draws the list.
#[derive(Debug, Clone)]
pub struct Overlay {
    pub rows: Vec<Row>,
    pub cursor: usize,
    pub top: Cell<usize>,
    pub view: Cell<usize>,
}

/// "neu", "fällig", "nochmal · in 3 Tagen", "gewusst".
pub fn state_word(card: Option<&Card>, today: NaiveDate) -> String {
    match card {
        None => "neu".into(),
        Some(c) if c.seen.is_none() => "neu".into(),
        Some(c) if c.is_due(today) => "fällig".into(),
        Some(c) => match c.due {
            Some(d) => format!("nochmal · {}", relative(today, d)),
            None => "gewusst".into(),
        },
    }
}

pub fn mode_word(write: bool) -> &'static str {
    if write { "Schreiben" } else { "Vorhersagen" }
}

impl Overlay {
    /// Rows grouped by chapter; the cursor starts on `current` (or the first example).
    pub fn new(items: Vec<Item>, current: usize) -> Self {
        let mut rows = Vec::new();
        let mut last_chapter = None;
        for item in items {
            if last_chapter != Some(item.chapter) {
                rows.push(Row::Chapter(item.chapter));
                last_chapter = Some(item.chapter);
            }
            rows.push(Row::Item(item));
        }
        let cursor = rows
            .iter()
            .position(|r| matches!(r, Row::Item(i) if i.idx == current))
            .or_else(|| rows.iter().position(|r| matches!(r, Row::Item(_))))
            .unwrap_or(0);
        Overlay { rows, cursor, top: Cell::new(0), view: Cell::new(10) }
    }

    fn item_rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows.iter().enumerate().filter(|(_, r)| matches!(r, Row::Item(_))).map(|(i, _)| i)
    }

    /// Example index under the cursor.
    pub fn selected(&self) -> usize {
        match self.rows.get(self.cursor) {
            Some(Row::Item(i)) => i.idx,
            _ => 0,
        }
    }

    /// The cursor goes to row `row` when that row is an example (a pointer over the list).
    pub fn point(&mut self, row: usize) {
        if matches!(self.rows.get(row), Some(Row::Item(_))) {
            self.cursor = row;
        }
    }

    /// Moves to the next (`+1`) or previous (`-1`) example; stops at the ends.
    pub fn step(&mut self, delta: isize) {
        let found = if delta > 0 {
            self.item_rows().find(|&r| r > self.cursor)
        } else {
            self.item_rows().filter(|&r| r < self.cursor).last()
        };
        if let Some(r) = found {
            self.cursor = r;
        }
    }

    /// A page up or down (the visible height), stopping at the ends.
    pub fn page(&mut self, delta: isize) {
        let n = self.view.get().max(1) as isize;
        let last = self.rows.len().saturating_sub(1) as isize;
        let target = (self.cursor as isize + delta * n).clamp(0, last) as usize;
        let found = if delta > 0 {
            self.item_rows().find(|&r| r >= target)
        } else {
            self.item_rows().filter(|&r| r <= target).last()
        };
        if let Some(r) = found {
            self.cursor = r;
        }
    }

    /// The first (`end == false`) or the last example.
    pub fn edge(&mut self, end: bool) {
        let found = if end { self.item_rows().last() } else { self.item_rows().next() };
        if let Some(r) = found {
            self.cursor = r;
        }
    }

    /// The first visible row for a view of `height` rows: the cursor stays in view.
    pub fn scroll_to_cursor(&self, height: usize) -> usize {
        let height = height.max(1);
        let mut top = self.top.get();
        if self.cursor < top {
            top = self.cursor;
        } else if self.cursor >= top + height {
            top = self.cursor + 1 - height;
        }
        self.top.set(top);
        self.view.set(height);
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(idx: usize, chapter: u32, name: &str) -> Item {
        Item { idx, chapter, name: name.into(), label: "x".into(), state: "neu".into(), mode: "Vorhersagen" }
    }

    fn sample() -> Overlay {
        Overlay::new(vec![item(0, 4, "04.05a"), item(1, 4, "04.05b"), item(2, 5, "05.06a"), item(3, 5, "05.06b")], 0)
    }

    #[test]
    fn rows_are_grouped_by_chapter_and_the_cursor_starts_on_current() {
        let o = Overlay::new(vec![item(0, 4, "a"), item(1, 4, "b"), item(2, 5, "c")], 2);
        assert_eq!(o.rows.len(), 5, "two chapter headers and three items");
        assert_eq!(o.rows[0], Row::Chapter(4));
        assert!(matches!(o.rows[3], Row::Chapter(5)));
        assert_eq!(o.selected(), 2);
    }

    #[test]
    fn steps_skip_chapter_headers_and_stop_at_the_ends() {
        let mut o = sample();
        o.step(1);
        assert_eq!(o.selected(), 1);
        o.step(1);
        assert_eq!(o.selected(), 2, "the header between chapters is skipped");
        o.step(1);
        o.step(1);
        assert_eq!(o.selected(), 3, "no move past the end");
        o.step(-1);
        assert_eq!(o.selected(), 2);
        o.edge(false);
        assert_eq!(o.selected(), 0);
        o.step(-1);
        assert_eq!(o.selected(), 0, "no wrap at the top");
    }

    #[test]
    fn home_and_end_go_to_the_ends() {
        let mut o = sample();
        o.edge(true);
        assert_eq!(o.selected(), 3);
        o.edge(false);
        assert_eq!(o.selected(), 0);
    }

    #[test]
    fn a_page_moves_by_the_view_and_lands_on_an_example() {
        let mut o = Overlay::new((0..30).map(|i| item(i, 1 + i as u32 / 10, "x")).collect(), 0);
        o.view.set(4);
        o.page(1);
        assert!(matches!(o.rows[o.cursor], Row::Item(_)));
        assert!(o.selected() >= 3, "a page is several rows: {}", o.selected());
        o.page(-1);
        assert_eq!(o.selected(), 0);
        o.edge(true);
        o.page(1);
        assert_eq!(o.selected(), 29, "no move past the end");
    }

    #[test]
    fn the_cursor_stays_in_view() {
        let mut o = Overlay::new((0..30).map(|i| item(i, 1, "x")).collect(), 0);
        assert_eq!(o.scroll_to_cursor(5), 0);
        o.edge(true);
        let top = o.scroll_to_cursor(5);
        assert!(o.cursor >= top && o.cursor < top + 5, "top {top} cursor {}", o.cursor);
    }

    #[test]
    fn state_words_follow_the_card() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let later_day = today + chrono::Days::new(3);
        assert_eq!(state_word(None, today), "neu");
        let due = Card { seen: Some(today), last: None, round: 0, due: Some(today) };
        assert_eq!(state_word(Some(&due), today), "fällig");
        let later = Card { seen: Some(today), last: None, round: 0, due: Some(later_day) };
        assert_eq!(state_word(Some(&later), today), "nochmal · in 3 Tagen");
        let done = Card { seen: Some(today), last: None, round: 0, due: None };
        assert_eq!(state_word(Some(&done), today), "gewusst");
        assert_eq!(mode_word(true), "Schreiben");
        assert_eq!(mode_word(false), "Vorhersagen");
    }
}
