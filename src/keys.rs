//! Terminal key events to [`Key`]. Kept apart from `main.rs` so the mapping is tested.

use crate::app::Key;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

pub fn map(ev: KeyEvent) -> Option<Key> {
    // Windows reports releases too.
    if ev.kind == KeyEventKind::Release {
        return None;
    }
    let ctrl = ev.modifiers.contains(KeyModifiers::CONTROL);
    let alt = ev.modifiers.contains(KeyModifiers::ALT);
    let shift = ev.modifiers.contains(KeyModifiers::SHIFT);
    Some(match ev.code {
        // AltGr on a German keyboard arrives as Ctrl+Alt: `\ { } [ ] @ | ~` are text.
        KeyCode::Char(c) if ctrl && alt => Key::Char(c),
        // Terminals that send Alt as ESC prefix: ESC b / ESC f arrive as Alt+b / Alt+f.
        KeyCode::Char('b') if alt => Key::WordLeft,
        KeyCode::Char('f') if alt => Key::WordRight,
        KeyCode::Char('c') if ctrl => Key::Quit,
        KeyCode::Char('u') if ctrl => Key::ClearLine,
        KeyCode::Char('l') if ctrl => Key::List,
        KeyCode::Char('r') if ctrl => Key::Restart,
        KeyCode::Char('z') if ctrl => Key::Undo,
        // Ctrl+Backspace is Ctrl+H in some terminals; Ctrl+W as in shells.
        KeyCode::Char('w' | 'h') if ctrl => Key::DeleteWord,
        KeyCode::Char(_) if ctrl => return None,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Backspace if ctrl || alt => Key::DeleteWord,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        // A line break in the prediction: Shift+Enter, or Alt+Enter where the terminal drops Shift.
        KeyCode::Enter if shift || alt => Key::ShiftEnter,
        KeyCode::Enter => Key::Enter,
        // Esc always reaches the program, in VS Code too: it opens and closes the menu.
        KeyCode::Esc => Key::Menu,
        KeyCode::Left if ctrl || alt => Key::WordLeft,
        KeyCode::Right if ctrl || alt => Key::WordRight,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up if alt => Key::CodeUp,
        KeyCode::Down if alt => Key::CodeDown,
        KeyCode::Up if shift => Key::PanelPageUp,
        KeyCode::Down if shift => Key::PanelPageDown,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(code: KeyCode, m: KeyModifiers) -> Option<Key> {
        map(KeyEvent::new(code, m))
    }

    #[test]
    fn ctrl_backspace_in_every_spelling() {
        assert_eq!(k(KeyCode::Backspace, KeyModifiers::CONTROL), Some(Key::DeleteWord));
        assert_eq!(k(KeyCode::Char('h'), KeyModifiers::CONTROL), Some(Key::DeleteWord));
        assert_eq!(k(KeyCode::Char('w'), KeyModifiers::CONTROL), Some(Key::DeleteWord));
        assert_eq!(k(KeyCode::Backspace, KeyModifiers::NONE), Some(Key::Backspace));
    }

    #[test]
    fn the_list_restart_and_undo_have_free_keys() {
        assert_eq!(k(KeyCode::Char('l'), KeyModifiers::CONTROL), Some(Key::List));
        assert_eq!(k(KeyCode::Char('r'), KeyModifiers::CONTROL), Some(Key::Restart));
        assert_eq!(k(KeyCode::Char('z'), KeyModifiers::CONTROL), Some(Key::Undo));
        assert_eq!(k(KeyCode::Char('u'), KeyModifiers::CONTROL), Some(Key::ClearLine), "Strg+U still clears");
    }

    /// VS Code's terminal and others swallow F-keys and Ctrl+E / Ctrl+G, so none of them is used.
    #[test]
    fn no_f_key_and_no_ctrl_e_or_g_does_anything() {
        for n in 1..=24 {
            for m in [KeyModifiers::NONE, KeyModifiers::SHIFT, KeyModifiers::CONTROL, KeyModifiers::ALT] {
                assert_eq!(k(KeyCode::F(n), m), None, "F{n} {m:?}");
            }
        }
        assert_eq!(k(KeyCode::Char('e'), KeyModifiers::CONTROL), None);
        assert_eq!(k(KeyCode::Char('g'), KeyModifiers::CONTROL), None);
    }

    #[test]
    fn esc_is_the_menu_and_ctrl_c_quits() {
        assert_eq!(k(KeyCode::Esc, KeyModifiers::NONE), Some(Key::Menu));
        assert_eq!(k(KeyCode::Char('c'), KeyModifiers::CONTROL), Some(Key::Quit));
    }

    #[test]
    fn scroll_and_word_keys() {
        let (n, s, a, c) = (KeyModifiers::NONE, KeyModifiers::SHIFT, KeyModifiers::ALT, KeyModifiers::CONTROL);
        assert_eq!(k(KeyCode::Up, n), Some(Key::Up));
        assert_eq!(k(KeyCode::Down, s), Some(Key::PanelPageDown));
        assert_eq!(k(KeyCode::Up, s), Some(Key::PanelPageUp));
        assert_eq!(k(KeyCode::Up, a), Some(Key::CodeUp));
        assert_eq!(k(KeyCode::Down, a), Some(Key::CodeDown));
        assert_eq!(k(KeyCode::Left, c), Some(Key::WordLeft));
        assert_eq!(k(KeyCode::Right, c), Some(Key::WordRight));
        assert_eq!(k(KeyCode::Char('b'), a), Some(Key::WordLeft));
        assert_eq!(k(KeyCode::Char('f'), a), Some(Key::WordRight));
    }

    #[test]
    fn altgr_characters_are_text() {
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        for c in ['\\', '{', '}', '[', ']', '@', '|', '~'] {
            assert_eq!(k(KeyCode::Char(c), altgr), Some(Key::Char(c)));
        }
    }

    #[test]
    fn releases_are_ignored_and_shift_types() {
        let mut ev = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        ev.kind = KeyEventKind::Release;
        assert_eq!(map(ev), None);
        assert_eq!(k(KeyCode::Char('A'), KeyModifiers::SHIFT), Some(Key::Char('A')));
        assert_eq!(k(KeyCode::Char('c'), KeyModifiers::CONTROL), Some(Key::Quit));
        assert_eq!(k(KeyCode::Char('x'), KeyModifiers::CONTROL), None);
    }
}
