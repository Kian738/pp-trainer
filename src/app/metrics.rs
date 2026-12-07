//! What the last frame measured.

/// What the last frame measured; the scroll keys need it. Written by `ui::draw`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metrics {
    /// Largest `task_off` (lines hidden above when scrolled to the top).
    pub task_max: usize,
    /// `task_off` that shows the end of the task text (figures come after it).
    pub text_end_off: usize,
    /// Largest `result_off`.
    pub result_max: usize,
    /// Rows of the right panel, for a page.
    pub page: usize,
    /// Rows of the output pane's text, for a page of the result.
    pub result_page: usize,
    /// `task_off` that puts each figure at the top of the task area.
    pub figures: Vec<usize>,
    /// The task offset that puts the `Aufgabe` row at the top.
    pub question_off: Option<usize>,
    /// Largest code scroll, once the code pane has been drawn.
    pub code_max: Option<usize>,
    /// The clickable rows of the last frame's task text and where they are (same order).
    pub actions: Vec<crate::ui::blocks::Action>,
    pub action_rects: Vec<ratatui::layout::Rect>,
    /// The clickable words of the last frame's task text and where they are.
    pub tokens: Vec<(ratatui::layout::Rect, crate::ui::tokens::Spot)>,
    /// `task_off` that puts the stage the Tipp just revealed at the top of the task area.
    pub tip_off: Option<usize>,
    /// The last frame was too small to draw (only a message): Esc and Strg+L open nothing.
    pub too_small: bool,
    /// The number literals on screen in the last frame (empty while variants are not allowed).
    pub numbers: Vec<super::NumberSpot>,
}
