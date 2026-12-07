//! Keys after the terminal layer mapped them.

/// Keys after the terminal layer mapped them (see `main.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Backspace,
    /// Ctrl+Backspace or Ctrl+W.
    DeleteWord,
    Delete,
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    /// Scroll the right panel by a line (↑ ↓, wheel over the panel).
    Up,
    Down,
    /// Scroll the right panel by a page (Shift+↑ ↓).
    PanelPageUp,
    PanelPageDown,
    /// Scroll the code (Alt+↑ ↓, wheel over the code).
    CodeUp,
    CodeDown,
    /// Scroll the task in the result phase, when the output pane has the arrow keys (the wheel
    /// over the task panel).
    TaskUp,
    TaskDown,
    /// Previous and next example.
    PageUp,
    PageDown,
    Tab,
    BackTab,
    /// Ctrl+U.
    ClearLine,
    /// Ctrl+L (or `l` in the menu): the list of all examples.
    List,
    /// Menu `h` or a click on the header notice: pull the new examples of the course repository.
    Pull,
    /// Menu `i`: build the script from the PDFs in Downloads (see `crate::import`).
    Import,
    /// Menu `e` or a click on the path: open the file in the editor.
    Open,
    /// Ctrl+R: a write task back to the course version ("von vorn").
    Restart,
    /// Ctrl+Z: take back the last "von vorn".
    Undo,
    /// Menu `a`: jump to the next figure of the task.
    Figure,
    /// Menu `b`: open the current figure in full size.
    OpenFigure,
    /// Menu `t` or a click on `Tipp n von m ›`: the next stage of the Tipp (write tasks).
    Tip,
    /// Menu `s`: read the script full screen.
    Script,
    /// Menu `g`: the script at the section the task refers to ("vgl. Abschnitt 5.5").
    Section,
    /// Menu `x`: run a write task's file as it is, without a save.
    Run,
    /// Shift+Enter: the previous match in the reader's search (Enter elsewhere).
    ShiftEnter,
    /// One row up or down in the reader (the wheel).
    ScrollUp,
    ScrollDown,
    /// Esc: closes the list or the menu, or opens the menu.
    Menu,
    /// Ctrl+C (and the menu's `q`): quit at once.
    Quit,
}
