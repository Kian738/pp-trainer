//! The pointer: hovering a button or a list row, and clicking. A click does exactly what the key
//! does, so the mouse never reaches a state the keys cannot.

use super::*;
use crate::ui::blocks::Action;
use crate::ui::tokens::Spot;

impl App {
    /// The pointer moved onto `spot`. Returns true when that changes what is drawn, so the
    /// screen is only drawn again then. A list row under the pointer gets a mark but not the
    /// selection: the keys own that, so a nudged mouse never pulls the cursor away (as in VS
    /// Code's quick pick). A click selects.
    pub fn on_hover(&mut self, spot: Option<Hover>) -> bool {
        if self.hover == spot {
            return false;
        }
        self.hover = spot;
        true
    }

    /// A key was pressed: the list's hover mark goes until the pointer really moves again.
    pub fn keys_take_over(&mut self) -> bool {
        let had = matches!(self.hover, Some(Hover::Row(_)));
        if had {
            self.hover = None;
        }
        had
    }

    /// The pointer did not move but the screen did (a resize, a box that closed): what it is on
    /// now. Only the highlight follows; the list cursor stays where the keys put it.
    pub fn rehover(&mut self, spot: Option<Hover>) -> bool {
        // Rows scrolling under a still pointer are not hovered: only a move marks a row.
        let spot = spot.filter(|s| !matches!(s, Hover::Row(_)));
        let changed = self.hover != spot;
        self.hover = spot;
        changed
    }

    /// A click on `spot`: a button runs its key, a list row opens its example, and a click
    /// outside the menu or the list closes it (like Esc does).
    pub fn on_click(&mut self, spot: Option<Hover>) -> Vec<Effect> {
        if self.reader.is_some() {
            return self.reader_click(spot);
        }
        match spot {
            None => vec![],
            Some(Hover::Outside) => {
                self.menu = false;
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
            Some(Hover::Scrollbar) => vec![],
            Some(Hover::Number(i)) => {
                let at = self.metrics.borrow().numbers.get(i).map(|n| n.rect.x);
                self.press_number(i, at.unwrap_or(0));
                vec![]
            }
            Some(Hover::Divider) => {
                self.dragging = true;
                vec![]
            }
            Some(Hover::OutputDivider) => {
                self.dragging_output = true;
                vec![]
            }
            Some(Hover::Token(i)) => {
                let spot = self.metrics.borrow().tokens.get(i).map(|t| t.1.clone());
                match spot {
                    Some(Spot::Copy(text)) => self.copy_command(&text),
                    Some(Spot::Section(num)) => self.open_section(&num),
                    Some(Spot::Page(p)) => self.open_page(p),
                    None => {}
                }
                vec![]
            }
            Some(Hover::Action(i)) => {
                let action = self.metrics.borrow().actions.get(i).cloned();
                match action {
                    Some(Action::Copy(cmd)) => {
                        self.copy_command(&cmd);
                        vec![]
                    }
                    Some(Action::Before(line)) => {
                        self.open_reader(Some(line));
                        vec![]
                    }
                    Some(Action::Goto { line, .. }) => self.edit_at(line),
                    Some(Action::Fig(_)) => self.on_key(Key::OpenFigure),
                    Some(Action::Tip) => self.on_key(Key::Tip),
                    Some(Action::Compiler) => {
                        self.toggle_compiler();
                        vec![]
                    }
                    Some(Action::ToTask) => {
                        self.tip_jump = None;
                        let to = { let m = self.metrics.borrow(); m.question_off.unwrap_or(m.task_max) };
                        self.task_off = Some(to);
                        vec![]
                    }
                    None => vec![],
                }
            }
        }
    }
}
