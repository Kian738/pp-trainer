//! Compare his prediction with the real output, word by word. Whitespace and line breaks
//! do not count: he types one line, the program prints several.

/// A word of the real output: line, byte range in that line, and whether he predicted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub hit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// His words, each with whether it appears in place in the output.
    pub predicted: Vec<(String, bool)>,
    pub actual: Vec<Word>,
}

impl Comparison {
    pub fn exact(&self) -> bool {
        self.predicted.iter().all(|w| w.1) && self.actual.iter().all(|w| w.hit)
    }

    /// Words that differ, counted on the larger side.
    pub fn misses(&self) -> usize {
        let a = self.predicted.iter().filter(|w| !w.1).count();
        let b = self.actual.iter().filter(|w| !w.hit).count();
        a.max(b)
    }
}

/// How his prediction relates to the output, by line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Exact,
    /// The first output line (1-based) with a word he did not predict, and he wrote something else there.
    Differs(usize),
    /// Everything he wrote was right but the output goes on: from this line (1-based) he left it out.
    Missing(usize),
}

impl Verdict {
    /// `stimmt`, `Zeile 2 anders`, `Zeile 2 fehlt`.
    pub fn text(self) -> String {
        match self {
            Verdict::Exact => "stimmt".into(),
            Verdict::Differs(n) => format!("Zeile {n} anders"),
            Verdict::Missing(n) => format!("Zeile {n} fehlt"),
        }
    }
}

impl Comparison {
    pub fn verdict(&self) -> Verdict {
        if self.exact() {
            return Verdict::Exact;
        }
        let all_predicted_hit = self.predicted.iter().all(|w| w.1);
        match self.actual.iter().find(|w| !w.hit) {
            Some(w) if all_predicted_hit => Verdict::Missing(w.line + 1),
            Some(w) => Verdict::Differs(w.line + 1),
            // He wrote extra words after everything the program printed.
            None => Verdict::Differs(self.actual.last().map_or(1, |w| w.line + 1)),
        }
    }
}

/// Above this many words per side the comparison is skipped (quadratic table).
const MAX_WORDS: usize = 2000;

pub fn compare(prediction: &str, output: &str) -> Comparison {
    let pred: Vec<&str> = prediction.split_whitespace().collect();
    let mut actual = Vec::new();
    for (line, text) in output.lines().enumerate() {
        let mut i = 0;
        for w in text.split_whitespace() {
            let start = i + text[i..].find(w).unwrap_or(0);
            actual.push(Word { line, start, end: start + w.len(), hit: false });
            i = start + w.len();
        }
    }
    let lines: Vec<&str> = output.lines().collect();
    let word = |w: &Word| &lines[w.line][w.start..w.end];
    let mut predicted: Vec<(String, bool)> = pred.iter().map(|w| (w.to_string(), false)).collect();
    if pred.len() > MAX_WORDS || actual.len() > MAX_WORDS {
        return Comparison { predicted, actual };
    }
    // Longest common subsequence over words.
    let (n, m) = (pred.len(), actual.len());
    let mut t = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[at(i, j)] = if pred[i] == word(&actual[j]) {
                t[at(i + 1, j + 1)] + 1
            } else {
                t[at(i + 1, j)].max(t[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if pred[i] == word(&actual[j]) {
            predicted[i].1 = true;
            actual[j].hit = true;
            i += 1;
            j += 1;
        } else if t[at(i + 1, j)] >= t[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Comparison { predicted, actual }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_breaks_do_not_count() {
        let c = compare("a: 127 b: 4294967295", "a: 127\nb: 4294967295\n");
        assert!(c.exact());
        assert_eq!(c.misses(), 0);
    }

    #[test]
    fn marks_the_wrong_word() {
        let c = compare("a: 127 b: 255", "a: 127\nb: 4294967295\n");
        assert!(!c.exact());
        assert_eq!(c.predicted.iter().map(|w| w.1).collect::<Vec<_>>(), [true, true, true, false]);
        let wrong: Vec<_> = c.actual.iter().filter(|w| !w.hit).collect();
        assert_eq!(wrong.len(), 1);
        assert_eq!((wrong[0].line, wrong[0].start, wrong[0].end), (1, 3, 13));
        assert_eq!(c.misses(), 1);
    }

    #[test]
    fn missing_and_extra_words() {
        let c = compare("Hallo", "Hallo Welt");
        assert!(!c.exact());
        assert_eq!(c.misses(), 1);
        let c = compare("Hallo schöne Welt", "Hallo Welt");
        assert_eq!(c.predicted[1], ("schöne".to_string(), false));
    }

    #[test]
    fn byte_ranges_survive_unicode_and_repeats() {
        let c = compare("ß: x", "  ß:  ß:\n");
        let w: Vec<_> = c.actual.iter().map(|w| (w.start, w.end)).collect();
        assert_eq!(w, [(2, 5), (7, 10)]);
    }

    #[test]
    fn empty_sides() {
        assert!(compare("", "").exact());
        assert!(!compare("", "x").exact());
        assert!(!compare("x", "").exact());
    }
}

#[cfg(test)]
mod verdict_tests {
    use super::*;

    #[test]
    fn verdicts_name_the_line() {
        assert_eq!(compare("a 1 b 2", "a 1\nb 2\n").verdict().text(), "stimmt");
        assert_eq!(compare("a 1 b 3", "a 1\nb 2\n").verdict(), Verdict::Differs(2));
        assert_eq!(compare("a 1", "a 1\nb 2\n").verdict().text(), "Zeile 2 fehlt");
        assert_eq!(compare("a 1 b 2 c", "a 1\nb 2\n").verdict(), Verdict::Differs(2), "extra words");
        assert_eq!(compare("x", "a\n").verdict(), Verdict::Differs(1));
    }
}
