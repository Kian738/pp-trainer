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
    Some(match ev.code {
        // AltGr on a German keyboard arrives as Ctrl+Alt: `\ { } [ ] @ | ~` are text.
        KeyCode::Char(c) if ctrl && alt => Key::Char(c),
        KeyCode::Char('c') if ctrl => Key::Quit,
        KeyCode::Char('e') if ctrl => Key::Open,
        KeyCode::Char('u') if ctrl => Key::ClearLine,
        // Ctrl+Backspace is Ctrl+H in some terminals; Ctrl+W as in shells.
        KeyCode::Char('w' | 'h') if ctrl => Key::DeleteWord,
        KeyCode::Char(_) if ctrl => return None,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Backspace if ctrl || alt => Key::DeleteWord,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Quit,
        KeyCode::Left if ctrl => Key::WordLeft,
        KeyCode::Right if ctrl => Key::WordRight,
        KeyCode::Left => Key::Left,
        KeyCode::Right => Key::Right,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Home => Key::Home,
        KeyCode::End => Key::End,
        KeyCode::PageUp => Key::PageUp,
        KeyCode::PageDown => Key::PageDown,
        KeyCode::Tab => Key::Tab,
        KeyCode::BackTab => Key::BackTab,
        KeyCode::F(1) => Key::Help,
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
