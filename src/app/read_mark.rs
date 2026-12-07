//! The read mark on the reader's scrollbar: the coloured part of the track ends in a handle. He
//! grabs the handle and drags it, the mark follows live and the footer names the page; release
//! keeps it, Strg+Z puts the old mark back. This is how a mark that went too far comes back.

use super::*;
use crate::reader as rd;
use std::time::Instant;

impl App {
    /// Track cell of the handle (the last coloured cell), on a track of `h` cells.
    pub(super) fn read_mark_cell(&self, h: usize) -> Option<usize> {
        let r = self.reader.as_ref()?;
        let (doc, _) = self.reader_view()?;
        let total = doc.rows.len();
        let seen_row = doc.rows.iter().rposition(|row| row.block <= r.seen.get()).map_or(0, |k| k + 1);
        rd::read_cells(seen_row, total, h).checked_sub(1)
    }

    /// Pressed at track cell `rel` (not on the thumb): grabs the mark when that is its handle.
    pub(super) fn grab_read_mark(&mut self, rel: usize, view: usize) -> bool {
        let Some(cell) = self.read_mark_cell(view) else { return false };
        if rel.abs_diff(cell) > 1 {
            return false;
        }
        if let Some(r) = self.reader.as_mut() {
            r.mark_drag = Some(r.seen.get());
        }
        true
    }

    /// The mark is held.
    pub fn read_mark_held(&self) -> bool {
        self.reader.as_ref().is_some_and(|r| r.mark_drag.is_some())
    }

    /// The held mark follows the pointer at screen row `y`. True when it moved.
    pub(super) fn read_mark_to(&mut self, y: u16) -> bool {
        let (_, total, view) = self.reader_dims();
        let Some((doc, _)) = self.reader_view() else { return false };
        let rel = (y.saturating_sub(super::reader::BODY_TOP) as usize).min(view.saturating_sub(1));
        let row = rd::row_of_cell(rel, total, view);
        let block = doc.rows.get(row).map_or(0, |r| r.block);
        let page = doc.rows.get(row).map_or(0, |r| r.page);
        let Some(r) = self.reader.as_ref() else { return false };
        if r.seen.get() == block {
            return false;
        }
        r.seen.set(block);
        // The view on screen starts resting anew, so it does not push the mark straight back.
        r.rest.set(None);
        self.toast = Some((format!("Lesemarke: S. {page}"), Instant::now()));
        true
    }

    /// He let go of the mark: it stays, and Strg+Z can take it back.
    pub(super) fn drop_read_mark(&mut self) -> bool {
        let Some(old) = self.reader.as_mut().and_then(|r| r.mark_drag.take()) else { return false };
        let page = self.reader_view().and_then(|(doc, _)| {
            let seen = self.reader.as_ref()?.seen.get();
            doc.rows.iter().find(|row| row.block >= seen).map(|row| row.page)
        });
        if let Some(r) = self.reader.as_mut() {
            r.mark_undo = (r.seen.get() != old).then_some(old);
        }
        if let Some(p) = page {
            self.toast = Some((format!("Lesemarke: S. {p} · Strg+Z nimmt zurück"), Instant::now()));
        }
        self.remember_reader();
        true
    }

    /// Strg+Z in the reader: the mark goes back to where it was before the last drag.
    pub(super) fn undo_read_mark(&mut self) {
        let Some(old) = self.reader.as_mut().and_then(|r| r.mark_undo.take()) else { return };
        if let Some(r) = self.reader.as_ref() {
            r.seen.set(old);
            r.rest.set(None);
        }
        self.toast = Some(("Lesemarke zurückgeholt".into(), Instant::now()));
        self.remember_reader();
    }
}
