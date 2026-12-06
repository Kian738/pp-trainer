//! The pointer: hovering a button or a list row, and clicking. A click does exactly what the key
//! does, so the mouse never reaches a state the keys cannot.

use super::*;

impl App {
    /// The pointer moved onto `spot`. Returns true when that changes what is drawn, so the
    /// screen is only drawn again then. Hovering a list row moves the list cursor onto it.
    pub fn on_hover(&mut self, spot: Option<Hover>) -> bool {
        if self.hover == spot {
            return false;
        }
        self.hover = spot;
        if let Some(Hover::Row(row)) = spot
            && let Some(list) = self.list.as_mut()
        {
            list.point(row);
        }
        true
    }

    /// The pointer did not move but the screen did (a resize, a box that closed): what it is on
    /// now. Only the highlight follows; the list cursor stays where the keys put it.
    pub fn rehover(&mut self, spot: Option<Hover>) -> bool {
        let changed = self.hover != spot;
        self.hover = spot;
        changed
    }

    /// A click on `spot`: a button runs its key, a list row opens its example, and a click
    /// outside the F1 box or the list closes it (like Esc does).
    pub fn on_click(&mut self, spot: Option<Hover>) -> Vec<Effect> {
        match spot {
            None => vec![],
            Some(Hover::Outside) => {
                self.help = false;
                self.list = None;
                vec![]
            }
            Some(Hover::Row(row)) => {
                if let Some(list) = self.list.as_mut() {
                    list.point(row);
                }
                self.on_key(Key::Enter)
            }
            Some(Hover::Key(k)) => self.on_key(k),
        }
    }
}
