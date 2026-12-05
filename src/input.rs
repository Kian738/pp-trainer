//! The one-line prediction field. Cursor counts chars, not bytes (he types `ß`, `ä`).

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LineInput {
    pub text: String,
    /// Char index of the cursor, `0..=len`.
    pub cursor: usize,
}

impl LineInput {
    fn byte(&self, char_idx: usize) -> usize {
        self.text.char_indices().nth(char_idx).map_or(self.text.len(), |(b, _)| b)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    pub fn insert(&mut self, c: char) {
        let b = self.byte(self.cursor);
        self.text.insert(b, c);
        self.cursor += 1;
    }

    pub fn backspace(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
            let b = self.byte(self.cursor);
            self.text.remove(b);
        }
    }

    pub fn delete(&mut self) {
        if self.cursor < self.len() {
            let b = self.byte(self.cursor);
            self.text.remove(b);
        }
    }

    pub fn left(&mut self) {
        self.cursor = self.cursor.saturating_sub(1);
    }

    pub fn right(&mut self) {
        self.cursor = (self.cursor + 1).min(self.len());
    }

    pub fn home(&mut self) {
        self.cursor = 0;
    }

    pub fn end(&mut self) {
        self.cursor = self.len();
    }

    /// Start of the word left of the cursor (skips spaces first), like Ctrl+← in Windows.
    fn word_start(&self) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.cursor;
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    pub fn word_left(&mut self) {
        self.cursor = self.word_start();
    }

    pub fn word_right(&mut self) {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = self.cursor;
        while i < chars.len() && !chars[i].is_whitespace() {
            i += 1;
        }
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        self.cursor = i;
    }

    /// Ctrl+Backspace: delete the word left of the cursor.
    pub fn delete_word(&mut self) {
        let start = self.word_start();
        let (a, b) = (self.byte(start), self.byte(self.cursor));
        self.text.replace_range(a..b, "");
        self.cursor = start;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(s: &str) -> LineInput {
        let mut i = LineInput::default();
        s.chars().for_each(|c| i.insert(c));
        i
    }

    #[test]
    fn ctrl_backspace_deletes_the_last_word() {
        let mut i = typed("a: 127 b: 255");
        i.delete_word();
        assert_eq!((i.text.as_str(), i.cursor), ("a: 127 b: ", 10));
        i.delete_word();
        assert_eq!(i.text, "a: 127 ");
        let mut j = typed("x   ");
        j.delete_word();
        assert_eq!(j.text, "", "trailing spaces go with the word");
    }

    #[test]
    fn ctrl_backspace_in_the_middle_keeps_the_rest() {
        let mut i = typed("eins zwei drei");
        i.word_left();
        i.delete_word();
        assert_eq!((i.text.as_str(), i.cursor), ("eins drei", 5));
    }

    #[test]
    fn umlauts_and_sharp_s() {
        let mut i = typed("ßä");
        i.left();
        i.insert('ö');
        assert_eq!(i.text, "ßöä");
        i.backspace();
        i.delete();
        assert_eq!(i.text, "ß");
        i.home();
        i.right();
        i.right();
        assert_eq!(i.cursor, 1);
    }

    #[test]
    fn word_jumps() {
        let mut i = typed("ab  cd ef");
        i.home();
        i.word_right();
        assert_eq!(i.cursor, 4);
        i.end();
        i.word_left();
        assert_eq!(i.cursor, 7);
        i.clear();
        assert_eq!(i, LineInput::default());
    }
}
