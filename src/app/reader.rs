//! The script reader on the app's side: opening and closing, scrolling, search, the section
//! list, the scrollbar drag and the copy click. Opening changes nothing but `reader` (and the
//! pointer's hover), so closing it is exactly the screen he left.

use super::*;
use crate::clipboard::Clipboard;
use crate::markup;
use crate::reader::{self as rd, Cached, Match, Reader, Search, Sections};
use crate::ui::blocks::{self, Action, Doc, Mode};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// How long the footer shows the answer to a copy.
const TOAST: Duration = Duration::from_secs(2);

/// The screen row of the text's first row (row 0 is the header).
pub const BODY_TOP: u16 = 1;

/// What a frame needs of the rendered script.
type View = (Rc<Doc>, Rc<Vec<String>>);

impl App {
    /// The clipboard copies go to (the shell sets the real one).
    pub fn set_clipboard(&mut self, c: Box<dyn Clipboard>) {
        self.clipboard = c;
    }

    /// The rows for the current text width, rendered once per width. A new width keeps the block
    /// at the top where it was.
    pub fn reader_view(&self) -> Option<View> {
        let (r, script) = (self.reader.as_ref()?, self.script.as_ref()?);
        let (width, view) = (r.width.get(), r.view.get());
        let mut cache = r.cache.borrow_mut();
        if let Some(c) = cache.as_ref().filter(|c| c.width == width && c.view == view) {
            return Some((c.doc.clone(), c.texts.clone()));
        }
        let old = cache.take();
        // Figures are drawn at their `@fig` row, fitted to the view (see `figure_size`).
        let max = (width.min(u16::MAX as usize) as u16, crate::ui::task::figure_max_rows(view));
        let mut sizer = |file: &str| self.figure_size(&script.dir.join(file), max);
        let doc = Rc::new(blocks::render_figs(&script.items, width, Mode::Reader, &markup::label_of, 0, Some(&mut sizer)));
        let texts: Vec<String> = doc.rows.iter().map(|row| row.line.spans.iter().map(|s| s.content.as_ref()).collect()).collect();
        let block = old.and_then(|o| o.doc.rows.get(r.top.get()).map(|row| row.block));
        let texts = Rc::new(texts);
        // The first row with text: the blank rows above a block would name the section before it.
        if let Some(i) = block.and_then(|b| (0..doc.rows.len()).find(|&k| doc.rows[k].block == b && !texts[k].trim().is_empty())) {
            r.top.set(i);
        }
        *cache = Some(Cached { width, view, doc: doc.clone(), texts: texts.clone() });
        Some((doc, texts))
    }

    /// Opens the reader at the script line `line`, else at the example's own text, else at its
    /// section's heading, else at the top.
    pub fn open_reader(&mut self, line: Option<usize>) {
        if self.script.is_none() || self.reader.is_some() {
            return;
        }
        self.reader = Some(Reader::new(0));
        let Some((doc, texts)) = self.reader_view() else { return };
        // A link names its line; otherwise he comes back where he left the script.
        let line = line.or(self.state.script_at).or(self.content.as_ref().and_then(|c| c.line));
        let block_of = |l: usize| self.script.as_ref().and_then(|s| s.items.iter().rposition(|i| i.line <= l));
        let row = match line {
            Some(l) => block_of(l).and_then(|b| (0..doc.rows.len()).find(|&k| doc.rows[k].block >= b && !texts[k].trim().is_empty())),
            None => self.section_row(&doc),
        };
        let seen = self.state.script_read.and_then(block_of).unwrap_or(0);
        if let Some(r) = &self.reader {
            r.top.set(row.unwrap_or(0).min(rd::max_top(doc.rows.len(), r.view.get())));
            r.seen.set(seen);
        }
        self.hover = None;
    }

    /// The sections the task text refers to ("vgl. Abschnitt 5.5"), in order.
    pub fn section_refs(&self) -> Vec<String> {
        self.content.as_ref().map(|c| crate::ui::tokens::section_refs(&c.task)).unwrap_or_default()
    }

    /// Opens the reader at the heading numbered `num`, else at the nearest one above it
    /// ("5.2.1" → "5.2"), else where `open_reader` would.
    pub fn open_section(&mut self, num: &str) {
        self.open_reader(None);
        let Some((doc, _)) = self.reader_view() else { return };
        let mut n = num.to_string();
        let row = loop {
            if let Some(h) = doc.heads.iter().find(|h| h.num == n) {
                break Some(h.row);
            }
            match n.rfind('.') {
                Some(k) => n.truncate(k),
                None => break None,
            }
        };
        if let (Some(row), Some(r)) = (row, &self.reader) {
            r.top.set(row.min(rd::max_top(doc.rows.len(), r.view.get())));
        }
    }

    /// Whether a click on `spot` leads somewhere: a section or a page the loaded script has.
    /// "Abschnitt 7.21 in [2]" (the C standard) or "S. 58" (before the script's pages) is no link.
    pub fn leads_somewhere(&self, spot: &crate::ui::tokens::Spot) -> bool {
        use crate::markup::Block;
        use crate::ui::tokens::Spot;
        let items = self.script.as_ref().map_or(&[][..], |s| &s.items[..]);
        match spot {
            Spot::Copy(_) => true,
            Spot::Section(n) => items.iter().any(|i| matches!(&i.block, Block::Heading { num, .. } if num == n)),
            Spot::Page(p) => items.iter().any(|i| i.block == Block::Page(*p)),
        }
    }

    /// Opens the reader at page `page` of the script.
    pub fn open_page(&mut self, page: u32) {
        let line = self.script.as_ref().and_then(|s| s.items.iter().find(|i| i.block == crate::markup::Block::Page(page))).map(|i| i.line);
        if line.is_some() {
            self.open_reader(line);
        }
    }

    /// The first row of the heading whose number starts the example's section ("4.5 Die …").
    fn section_row(&self, doc: &Doc) -> Option<usize> {
        let section = self.content.as_ref()?.section.split_whitespace().next()?.trim_end_matches('.').to_string();
        doc.heads.iter().find(|h| !section.is_empty() && h.num == section).map(|h| h.row)
    }

    pub(super) fn close_reader(&mut self) {
        self.remember_reader();
        self.reader = None;
        self.hover = None;
    }

    /// Keeps where he is and how far he read in the script, for the next time it opens.
    pub(super) fn remember_reader(&mut self) {
        let (Some(r), Some(script)) = (self.reader.as_ref(), self.script.as_ref()) else { return };
        let Some((doc, _)) = self.reader_view() else { return };
        r.settle(Instant::now());
        let line_of = |b: usize| script.items.get(b).map(|i| i.line);
        let at = doc.rows.get(r.top.get()).and_then(|row| line_of(row.block));
        let read = line_of(r.seen.get()).or(self.state.script_read);
        if (at, read) != (self.state.script_at, self.state.script_read) {
            self.state.script_at = at;
            self.state.script_read = read;
            let _ = self.store.save(&self.state);
        }
    }

    // ---- geometry -------------------------------------------------------------------------

    pub(super) fn reader_dims(&self) -> (usize, usize, usize) {
        let total = self.reader_view().map_or(0, |(d, _)| d.rows.len());
        let view = self.reader.as_ref().map_or(1, |r| r.view.get());
        let top = self.reader.as_ref().map_or(0, |r| r.top.get());
        (top, total, view)
    }

    fn set_top(&self, top: usize) {
        let (_, total, view) = self.reader_dims();
        if let Some(r) = &self.reader {
            r.top.set(top.min(rd::max_top(total, view)));
        }
    }

    fn scroll_reader(&self, rows: isize) {
        let (top, ..) = self.reader_dims();
        self.set_top(top.saturating_add_signed(rows));
    }

    fn page_rows(&self) -> isize {
        self.reader_dims().2.saturating_sub(2).max(1) as isize
    }

    // ---- keys -----------------------------------------------------------------------------

    pub(super) fn on_reader_key(&mut self, key: Key) -> Vec<Effect> {
        if key == Key::Quit {
            return self.quit();
        }
        let Some(r) = &self.reader else { return vec![] };
        if r.sections.is_some() {
            self.on_sections_key(key);
        } else if r.search.is_some() {
            self.on_search_key(key);
        } else {
            self.on_read_key(key);
        }
        vec![]
    }

    fn on_read_key(&mut self, key: Key) {
        let page = self.page_rows();
        match key {
            Key::Menu => self.close_reader(),
            Key::Up | Key::ScrollUp => self.scroll_reader(-1),
            Key::Down | Key::ScrollDown => self.scroll_reader(1),
            Key::PageUp | Key::PanelPageUp => self.scroll_reader(-page),
            Key::PageDown | Key::PanelPageDown | Key::Char(' ') => self.scroll_reader(page),
            Key::Home => self.set_top(0),
            Key::End => self.set_top(usize::MAX),
            Key::Char('/') => {
                let anchor = self.reader_dims().0;
                if let Some(r) = self.reader.as_mut() {
                    r.search = Some(Search { input: LineInput::default(), cur: 0, anchor });
                }
            }
            Key::List => self.open_sections(),
            Key::Undo => self.undo_read_mark(),
            _ => {}
        }
    }

    // ---- search ---------------------------------------------------------------------------

    /// All hits of the open search, in text order.
    pub fn search_matches(&self) -> Vec<Match> {
        let query = self.reader.as_ref().and_then(|r| r.search.as_ref()).map_or("", |s| s.input.text.as_str());
        match self.reader_view() {
            Some((_, texts)) => rd::find_all(&texts, query),
            None => vec![],
        }
    }

    fn on_search_key(&mut self, key: Key) {
        let page = self.page_rows();
        let Some(s) = self.reader.as_mut().and_then(|r| r.search.as_mut()) else { return };
        let mut edited = true;
        match key {
            // Closes the field; the highlights go, the text stays where the match put it.
            Key::Menu => return self.close_search(),
            Key::Char(c) => s.input.insert(c),
            Key::Backspace if s.input.text.is_empty() => return self.close_search(),
            Key::Backspace => s.input.backspace(),
            Key::DeleteWord => s.input.delete_word(),
            Key::Delete => s.input.delete(),
            Key::ClearLine => s.input.clear(),
            Key::Left => s.input.left(),
            Key::Right => s.input.right(),
            Key::WordLeft => s.input.word_left(),
            Key::WordRight => s.input.word_right(),
            Key::Home => s.input.home(),
            Key::End => s.input.end(),
            Key::Enter | Key::Down => return self.next_match(true),
            Key::ShiftEnter | Key::Up => return self.next_match(false),
            Key::ScrollUp => return self.scroll_reader(-1),
            Key::ScrollDown => return self.scroll_reader(1),
            Key::PageUp | Key::PanelPageUp => return self.scroll_reader(-page),
            Key::PageDown | Key::PanelPageDown => return self.scroll_reader(page),
            _ => edited = false,
        }
        if edited {
            self.first_match();
        }
    }

    fn close_search(&mut self) {
        if let Some(r) = self.reader.as_mut() {
            r.search = None;
        }
    }

    /// After an edit: the first match at or after where the search began.
    fn first_match(&mut self) {
        let matches = self.search_matches();
        let Some(s) = self.reader.as_mut().and_then(|r| r.search.as_mut()) else { return };
        let Some(i) = rd::first_from(&matches, s.anchor) else {
            s.cur = 0;
            return;
        };
        s.cur = i;
        let row = matches[i].row;
        self.show_match(row);
    }

    fn next_match(&mut self, forward: bool) {
        let matches = self.search_matches();
        let Some(s) = self.reader.as_mut().and_then(|r| r.search.as_mut()) else { return };
        if matches.is_empty() {
            return;
        }
        s.cur = rd::step(s.cur.min(matches.len() - 1), matches.len(), forward);
        let row = matches[s.cur].row;
        self.show_match(row);
    }

    /// The match row goes about a third from the top.
    fn show_match(&self, row: usize) {
        let view = self.reader_dims().2;
        self.set_top(row.saturating_sub(view / 3));
    }

    // ---- sections -------------------------------------------------------------------------

    fn open_sections(&mut self) {
        let Some((doc, _)) = self.reader_view() else { return };
        if doc.heads.is_empty() {
            return;
        }
        let here = doc.rows.get(self.reader_dims().0).and_then(|r| r.head);
        if let Some(r) = self.reader.as_mut() {
            r.sections = Some(Sections::new(here));
        }
    }

    /// Headings the section list shows now.
    pub fn section_list(&self) -> Vec<usize> {
        let filter = self.reader.as_ref().and_then(|r| r.sections.as_ref()).map_or("", |s| s.filter.text.as_str());
        self.reader_view().map_or(vec![], |(doc, _)| rd::filter_heads(&doc.heads, filter))
    }

    fn on_sections_key(&mut self, key: Key) {
        let visible = self.section_list();
        let Some(s) = self.reader.as_mut().and_then(|r| r.sections.as_mut()) else { return };
        let last = visible.len().saturating_sub(1);
        let page = s.view.get().saturating_sub(1).max(1);
        let keep = visible.get(s.cursor).copied();
        let mut edited = true;
        match key {
            Key::Menu => {
                if let Some(r) = self.reader.as_mut() {
                    r.sections = None;
                }
                return;
            }
            Key::Enter => return self.jump_to_section(),
            Key::Up | Key::ScrollUp => s.cursor = s.cursor.saturating_sub(1),
            Key::Down | Key::ScrollDown => s.cursor = (s.cursor + 1).min(last),
            Key::PageUp => s.cursor = s.cursor.saturating_sub(page),
            Key::PageDown => s.cursor = (s.cursor + page).min(last),
            Key::PanelPageUp => s.cursor = s.cursor.saturating_sub(page),
            Key::PanelPageDown => s.cursor = (s.cursor + page).min(last),
            Key::Home if s.filter.text.is_empty() => s.cursor = 0,
            Key::End if s.filter.text.is_empty() => s.cursor = last,
            Key::Char(c) => s.filter.insert(c),
            Key::Backspace => s.filter.backspace(),
            Key::DeleteWord => s.filter.delete_word(),
            Key::Delete => s.filter.delete(),
            Key::ClearLine => s.filter.clear(),
            Key::Left => s.filter.left(),
            Key::Right => s.filter.right(),
            Key::Home => s.filter.home(),
            Key::End => s.filter.end(),
            _ => edited = false,
        }
        if edited && matches!(key, Key::Char(_) | Key::Backspace | Key::DeleteWord | Key::Delete | Key::ClearLine) {
            // The cursor stays on the same heading when the filter still shows it.
            let now = self.section_list();
            if let Some(s) = self.reader.as_mut().and_then(|r| r.sections.as_mut()) {
                s.cursor = keep.and_then(|h| now.iter().position(|&i| i == h)).unwrap_or(0);
            }
        }
    }

    /// Enter on the list, or a click on a row: the heading goes to the top, the list closes.
    fn jump_to_section(&mut self) {
        let visible = self.section_list();
        let Some((doc, _)) = self.reader_view() else { return };
        let cursor = self.reader.as_ref().and_then(|r| r.sections.as_ref()).map_or(0, |s| s.cursor);
        if let Some(h) = visible.get(cursor).and_then(|&i| doc.heads.get(i)) {
            self.set_top(h.row);
        }
        if let Some(r) = self.reader.as_mut() {
            r.sections = None;
        }
    }

    // ---- pointer --------------------------------------------------------------------------

    /// A click while the reader is open.
    pub(super) fn reader_click(&mut self, spot: Option<Hover>) -> Vec<Effect> {
        match spot {
            Some(Hover::Key(k)) => return self.on_key(k),
            Some(Hover::Row(i)) => {
                if let Some(s) = self.reader.as_mut().and_then(|r| r.sections.as_mut()) {
                    s.cursor = i;
                    self.jump_to_section();
                }
            }
            Some(Hover::Outside) => {
                if let Some(r) = self.reader.as_mut() {
                    r.sections = None;
                }
            }
            Some(Hover::Action(i)) => {
                let action = self.reader.as_ref().and_then(|r| r.actions.borrow().get(i).cloned());
                match (action, &self.script) {
                    (Some(Action::Copy(cmd)), _) => self.copy_command(&cmd),
                    (Some(Action::Fig(file)), Some(s)) => return vec![Effect::Open(s.dir.join(file))],
                    _ => {}
                }
            }
            _ => {}
        }
        vec![]
    }

    /// Puts the command on the clipboard and tells him in the footer.
    pub(super) fn copy_command(&mut self, cmd: &str) {
        let text = if self.clipboard.copy(cmd) { format!("kopiert: {cmd}") } else { "Kopieren ging nicht".to_string() };
        self.toast = Some((text, Instant::now()));
        self.copied = Some(cmd.to_string());
    }

    /// A note in the footer that stays for `secs` (at least the toast's two seconds): the
    /// content.zip taken at start. The start time is set ahead; `elapsed` saturates at zero.
    pub fn notify(&mut self, text: String, secs: u64) {
        let ahead = Duration::from_secs(secs).saturating_sub(TOAST);
        self.toast = Some((text, Instant::now() + ahead));
        self.copied = None;
    }

    /// For the row of `cmd`, right after it was clicked: whether the copy worked.
    pub fn copy_flash(&self, cmd: &str) -> Option<bool> {
        let t = self.toast()?;
        (self.copied.as_deref() == Some(cmd)).then(|| t.starts_with("kopiert"))
    }

    /// The footer's answer to the last copy, while it is still fresh.
    pub fn toast(&self) -> Option<&str> {
        self.toast.as_ref().filter(|(_, at)| at.elapsed() < TOAST).map(|(t, _)| t.as_str())
    }

    #[cfg(test)]
    pub(crate) fn expire_toast_for_test(&mut self) {
        if let Some((_, at)) = self.toast.as_mut() {
            *at = Instant::now().checked_sub(TOAST * 2).unwrap_or(*at);
        }
    }

    /// True once when the toast has run out: the screen needs a redraw.
    pub fn toast_expired(&mut self) -> bool {
        let gone = self.toast.as_ref().is_some_and(|(_, at)| at.elapsed() >= TOAST);
        if gone {
            self.toast = None;
            self.copied = None;
        }
        gone
    }

    // ---- the scrollbar --------------------------------------------------------------------

    /// The pointer went down on the scrollbar at screen row `y`. On the thumb it is grabbed where
    /// it is; on the track the thumb's middle jumps under the pointer. Both start a drag.
    pub fn reader_press(&mut self, y: u16) {
        let (top, total, view) = self.reader_dims();
        let rel = (y.saturating_sub(BODY_TOP) as usize).min(view.saturating_sub(1));
        let (start, len) = rd::thumb(top, total, view, view);
        let on_thumb = rel >= start && rel < start + len;
        if !on_thumb && self.grab_read_mark(rel, view) {
            self.read_mark_to(y);
            return;
        }
        if let Some(r) = self.reader.as_mut() {
            r.drag = Some(if on_thumb { rel - start } else { len / 2 });
        }
        if !on_thumb {
            self.reader_drag_to(y);
        }
    }

    /// The held thumb follows the pointer; `top` and with it the header change live. A heading
    /// within one track cell of the target pulls it in. True when the screen changed.
    pub fn reader_drag_to(&mut self, y: u16) -> bool {
        if self.read_mark_held() {
            return self.read_mark_to(y);
        }
        let Some(grab) = self.reader.as_ref().and_then(|r| r.drag) else { return false };
        let (top, total, view) = self.reader_dims();
        let Some((doc, _)) = self.reader_view() else { return false };
        let rel = y.saturating_sub(BODY_TOP) as usize;
        let (_, len) = rd::thumb(0, total, view, view);
        let start = rel.saturating_sub(grab).min(view.saturating_sub(len));
        let heads: Vec<usize> = doc.heads.iter().filter(|h| h.level <= 2).map(|h| h.row).collect();
        let next = rd::snap(rd::top_for(start, total, view, view), &heads, (total / view.max(1)).max(1));
        self.set_top(next);
        self.reader_dims().0 != top
    }

    /// The thumb is held.
    pub fn reader_dragging(&self) -> bool {
        self.reader.as_ref().is_some_and(|r| r.drag.is_some() || r.mark_drag.is_some())
    }
}
