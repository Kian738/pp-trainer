//! "Zahl ziehen": after the real run of a predict task he grabs a number in the code and drags it.
//! The value changes live in the code; on release the example runs with it and the output pane
//! shows that output (`mit 7 statt 5`). The grade, `results`, `cards` and the files are never touched.

use super::*;
use crate::highlight::{self, Tok};
use ratatui::layout::Rect;
use std::ops::Range;

/// Largest distance of a dragged value from zero.
pub const LIMIT: i64 = 999_999;

/// A number he can grab: where it is on screen and which literal of the code it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberSpot {
    pub rect: Rect,
    /// Code line (0-based) and the index among the grabbable literals of that line. The index
    /// stays valid when a value changes its digits, so it finds the literal in the original code.
    pub line: usize,
    pub nth: usize,
    pub value: i64,
}

/// One "what if": the original code, the number that changed and what came of it.
#[derive(Debug, Clone)]
pub struct Variant {
    base: String,
    line: usize,
    nth: usize,
    pub from: i64,
    pub to: i64,
    /// The value when he took hold; the drag adds the columns moved since.
    anchor: i64,
    pub(super) start_col: u16,
    held: bool,
    changed: bool,
    pending: Option<u64>,
    /// The variant's output; none while it runs, and none before the first run.
    pub outcome: Option<Outcome>,
}

impl Variant {
    /// `mit 7 statt 5`.
    pub fn label(&self) -> String {
        format!("mit {} statt {}", self.to, self.from)
    }

    /// He holds the number: what is shown is the old output, dimmed.
    pub fn held(&self) -> bool {
        self.held
    }

    /// Run `id` is the one he waits for; an older run (a newer drag superseded it) is not.
    pub fn is_pending(&self, id: u64) -> bool {
        self.pending == Some(id)
    }

    pub fn running(&self) -> bool {
        self.pending.is_some()
    }

    /// This is the number the variant changed.
    pub fn is_at(&self, line: usize, nth: usize) -> bool {
        self.line == line && self.nth == nth
    }
}

/// A decimal integer literal (`42`, `7u`, `10UL`) as `(digit count, value)`. Hex, octal, floats,
/// binary and anything too big for i64 are not grabbable.
pub fn literal(tok: &str) -> Option<(usize, i64)> {
    let digits = tok.bytes().take_while(u8::is_ascii_digit).count();
    let (num, suffix) = tok.split_at(digits);
    let plain = !num.is_empty() && (num == "0" || !num.starts_with('0'));
    (plain && suffix.len() <= 3 && suffix.bytes().all(|b| matches!(b, b'u' | b'U' | b'l' | b'L')))
        .then(|| num.parse().ok().map(|v| (digits, v)))
        .flatten()
}

/// The grabbable literals of one code line as byte ranges of their digits in `raw` (the line as
/// the file has it, tabs included). Same walk as the drawing, so the indexes agree.
fn digits_in(raw: &str, in_block: &mut bool) -> Vec<Range<usize>> {
    let text = raw.replace('\t', "    ");
    highlight::line(&text, in_block)
        .into_iter()
        .filter(|(t, _)| *t == Tok::Number)
        .filter_map(|(_, r)| literal(&text[r.clone()]).map(|(n, _)| original_offset(raw, r.start)..original_offset(raw, r.start) + n))
        .collect()
}

/// Byte offset in `raw` of byte `expanded` of the tab-expanded line.
fn original_offset(raw: &str, expanded: usize) -> usize {
    let mut at = 0;
    for (i, c) in raw.char_indices() {
        if at >= expanded {
            return i;
        }
        at += if c == '\t' { 4 } else { c.len_utf8() };
    }
    raw.len()
}

/// `code` with the `nth` grabbable literal of `line` set to `value`.
fn with_value(code: &str, line: usize, nth: usize, value: i64) -> Option<String> {
    let mut in_block = false;
    let mut start = 0;
    for (i, raw) in code.split_inclusive('\n').enumerate() {
        let body = raw.trim_end_matches(['\n', '\r']);
        let found = digits_in(body, &mut in_block);
        if i == line {
            let r = found.get(nth)?;
            // A minus would join with one in front (`a-5`): negative values go in brackets.
            let text = if value < 0 { format!("({value})") } else { value.to_string() };
            return Some(format!("{}{text}{}", &code[..start + r.start], &code[start + r.end..]));
        }
        start += raw.len();
    }
    None
}

impl App {
    /// Numbers can be dragged: a predict task whose result is on screen, nothing laid over it.
    pub fn variants_allowed(&self) -> bool {
        self.phase == Phase::Result && !self.is_write() && self.reader.is_none() && !self.menu && self.list.is_none()
    }

    /// A number is held down.
    pub fn number_held(&self) -> bool {
        self.variant.as_ref().is_some_and(Variant::held)
    }

    /// Pressed on number `i` of the last frame, at screen column `col`.
    pub fn press_number(&mut self, i: usize, col: u16) {
        let spot = self.metrics.borrow().numbers.get(i).cloned();
        let Some(spot) = spot.filter(|_| self.variants_allowed()) else { return };
        let same = self.variant.as_ref().is_some_and(|v| v.is_at(spot.line, spot.nth));
        if !same {
            // Another number: the code goes back first, so the old change does not stay.
            let base = self.variant.take().map_or_else(|| self.code.clone(), |v| v.base);
            self.code = base.clone();
            self.variant = Some(Variant {
                base,
                line: spot.line,
                nth: spot.nth,
                from: spot.value,
                to: spot.value,
                anchor: spot.value,
                start_col: col,
                held: true,
                changed: false,
                pending: None,
                outcome: None,
            });
            return;
        }
        if let Some(v) = self.variant.as_mut() {
            (v.anchor, v.start_col, v.held, v.changed, v.pending) = (v.to, col, true, false, None);
        }
    }

    /// The pointer is at screen column `col` while the number is held. True when the code changed.
    pub fn number_drag_to(&mut self, col: u16) -> bool {
        let Some(v) = self.variant.as_mut().filter(|v| v.held) else { return false };
        let step = i64::from(col) - i64::from(v.start_col);
        // A detent on the original: the first column either way is not yet a change, and it costs
        // that column, so the neighbours (1 → 0) stay reachable instead of being jumped over.
        let at = if v.anchor == v.from { step - step.signum() } else { step };
        let to = (v.anchor + at).clamp(-LIMIT, LIMIT);
        if to == v.to {
            return false;
        }
        (v.to, v.changed, v.pending) = (to, true, None);
        let Some(code) = with_value(&v.base, v.line, v.nth, to) else { return false };
        self.code = code;
        true
    }

    /// He let go: the changed value runs, the original value shows the real result again.
    pub fn end_number_drag(&mut self) -> Vec<Effect> {
        let Some(v) = self.variant.as_mut().filter(|v| v.held) else { return vec![] };
        v.held = false;
        if v.to == v.from {
            self.drop_variant();
            return vec![];
        }
        if !v.changed && v.outcome.is_some() {
            return vec![];
        }
        let (Some(e), Some(f)) = (self.current(), self.file_name()) else { return vec![] };
        let id = self.next_id + 1;
        let job = Job { id, example: e.name.clone(), file: f.to_string(), path: self.src.path(&e.name, f), stdin: self.input_for(&e.name), args: self.args_for() };
        self.next_id = id;
        if let Some(v) = self.variant.as_mut() {
            (v.pending, v.outcome) = (Some(id), None);
        }
        vec![Effect::RunVariant { job, code: self.code.clone() }]
    }

    /// The pending variant run answered.
    pub(super) fn on_variant_outcome(&mut self, outcome: Outcome) {
        if let Some(v) = self.variant.as_mut() {
            (v.pending, v.outcome) = (None, Some(outcome));
        }
    }

    /// Back to the real code and the real result.
    pub fn drop_variant(&mut self) {
        if let Some(v) = self.variant.take() {
            self.code = v.base;
        }
    }

    /// The keyboard path: Strg+←/→ picks the previous/next number on screen, + and − change it
    /// live in the code, Enter runs it (like letting go). `None` when the key is not for it.
    pub(super) fn on_number_key(&mut self, key: Key) -> Option<Vec<Effect>> {
        if !self.variants_allowed() {
            return None;
        }
        match key {
            Key::WordLeft | Key::WordRight => {
                self.pick_number(key == Key::WordRight);
                Some(vec![])
            }
            Key::Char(c @ ('+' | '-')) if self.variant.is_some() => {
                self.step_number(if c == '+' { 1 } else { -1 });
                Some(vec![])
            }
            Key::Enter if self.variant.as_ref().is_some_and(|v| v.changed && v.to != v.from) => {
                if let Some(v) = self.variant.as_mut() {
                    v.held = true;
                }
                let effects = self.end_number_drag();
                if let Some(v) = self.variant.as_mut() {
                    v.changed = false;
                }
                Some(effects)
            }
            _ => None,
        }
    }

    /// The next (or previous) number of the last frame after the picked one; the first with none.
    fn pick_number(&mut self, forward: bool) {
        let spots = self.metrics.borrow().numbers.clone();
        if spots.is_empty() {
            self.set_hint("keine Zahl zum Ziehen");
            return;
        }
        let n = spots.len();
        let at = self.variant.as_ref().and_then(|v| spots.iter().position(|s| v.is_at(s.line, s.nth)));
        let i = match at {
            Some(i) if forward => (i + 1) % n,
            Some(i) => (i + n - 1) % n,
            None if forward => 0,
            None => n - 1,
        };
        self.press_number(i, spots[i].rect.x);
        if let Some(v) = self.variant.as_mut() {
            v.held = false;
        }
    }

    /// + or − on the picked number: the code shows the value at once, Enter runs it.
    fn step_number(&mut self, by: i64) {
        let Some(v) = self.variant.as_mut() else { return };
        let to = (v.to + by).clamp(-LIMIT, LIMIT);
        let Some(code) = with_value(&v.base, v.line, v.nth, to) else { return };
        (v.to, v.changed, v.pending, v.outcome) = (to, true, None, None);
        self.code = code;
    }

    /// Picked with the keyboard and changed, but not run yet.
    pub fn number_waits(&self) -> bool {
        self.variant.as_ref().is_some_and(|v| !v.held && v.changed && v.to != v.from)
    }

    /// Keys that leave the variant alone: scrolling and the overlays.
    pub(super) fn keeps_variant(key: Key) -> bool {
        matches!(
            key,
            Key::Up | Key::Down | Key::PanelPageUp | Key::PanelPageDown | Key::TaskUp | Key::TaskDown | Key::CodeUp | Key::CodeDown | Key::Menu | Key::List
        )
    }
}
