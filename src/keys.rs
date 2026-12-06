//! Terminal key events to [`Key`]. Kept apart from `main.rs` so the mapping is tested.

use crate::app::Key;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

/// What the screen calls the keys that VS Code's terminal would swallow as Ctrl+G / F1.
pub const PULL_KEY: &str = "F9";
pub const HELP_KEY: &str = "F8";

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
        KeyCode::Char('e') if ctrl => Key::Open,
        KeyCode::Char('u') if ctrl => Key::ClearLine,
        KeyCode::Char('l') if ctrl => Key::List,
        KeyCode::Char('g') if ctrl => Key::Pull,
        KeyCode::Char('r') if ctrl => Key::Restart,
        KeyCode::Char('z') if ctrl => Key::Undo,
        // Ctrl+Backspace is Ctrl+H in some terminals; Ctrl+W as in shells.
        KeyCode::Char('w' | 'h') if ctrl => Key::DeleteWord,
        KeyCode::Char(_) if ctrl => return None,
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Backspace if ctrl || alt => Key::DeleteWord,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Enter => Key::Enter,
        KeyCode::Esc => Key::Quit,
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
        // F1 and Ctrl+G are VS Code commands (command palette, recent directory): they never reach
        // the shell there. F8 and F9 are not on its skip list; the old keys stay outside VS Code.
        KeyCode::F(1 | 8) => Key::Help,
        KeyCode::F(9) => Key::Pull,
        // Ctrl+E is swallowed by VS Code's terminal (quick open); F4 reaches the program.
        KeyCode::F(4) => Key::Open,
        KeyCode::F(2) if shift => Key::OpenFigure,
        KeyCode::F(2) => Key::Figure,
        // Some terminals send Shift+F2 as F14.
        KeyCode::F(14) => Key::OpenFigure,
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
    fn the_list_and_the_course_pull_have_free_keys() {
        assert_eq!(k(KeyCode::Char('l'), KeyModifiers::CONTROL), Some(Key::List));
        assert_eq!(k(KeyCode::Char('g'), KeyModifiers::CONTROL), Some(Key::Pull));
        assert_eq!(k(KeyCode::Char('u'), KeyModifiers::CONTROL), Some(Key::ClearLine), "Strg+U still clears");
    }

    #[test]
    fn vscode_passes_these_keys_and_f4_opens_the_file() {
        assert_eq!(k(KeyCode::Char('r'), KeyModifiers::CONTROL), Some(Key::Restart));
        assert_eq!(k(KeyCode::Char('z'), KeyModifiers::CONTROL), Some(Key::Undo));
        assert_eq!(k(KeyCode::F(4), KeyModifiers::NONE), Some(Key::Open));
        assert_eq!(k(KeyCode::Char('e'), KeyModifiers::CONTROL), Some(Key::Open), "still works outside VS Code");
    }

    /// VS Code's terminal keeps F1 (command palette) and Ctrl+G (recent directory) for itself, so
    /// the screen advertises F8 and F9; the old keys still work in other terminals.
    #[test]
    fn help_and_pull_have_keys_vscode_passes_on() {
        assert_eq!(k(KeyCode::F(8), KeyModifiers::NONE), Some(Key::Help));
        assert_eq!(k(KeyCode::F(9), KeyModifiers::NONE), Some(Key::Pull));
        assert_eq!(k(KeyCode::F(1), KeyModifiers::NONE), Some(Key::Help));
        assert_eq!((PULL_KEY, HELP_KEY), ("F9", "F8"));
    }

    #[test]
    fn f2_opens_a_figure() {
        assert_eq!(k(KeyCode::F(2), KeyModifiers::NONE), Some(Key::Figure));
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
        assert_eq!(k(KeyCode::F(2), s), Some(Key::OpenFigure));
        assert_eq!(k(KeyCode::F(14), n), Some(Key::OpenFigure));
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
