//! The clickable words of a prose row of the task: an inline code token, a number or a hex
//! literal (a click copies it) and "Abschnitt 5.2", "Kapitel 5" or "S. 79" (a click opens the
//! script there).

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

/// What a click on a word does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Spot {
    /// Copy this text.
    Copy(String),
    /// Open the script at the heading with this number ("5.2").
    Section(String),
    /// Open the script at this page of the PDF ("S. 79").
    Page(u32),
}

/// A clickable word: its first column in the row, its width in columns, what it does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub col: usize,
    pub width: usize,
    pub spot: Spot,
    /// An inline code run (coloured), not a number or a link.
    pub code: bool,
    /// One part of a code run the wrap split over rows: its `Copy` holds the whole run.
    pub joined: bool,
}

/// The word that names a section in the text.
const SECTION: &str = "Abschnitt ";

/// The section numbers `text` refers to ("vgl. Abschnitt 5.5"), in order, without repeats.
pub fn section_refs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (at, _) in text.match_indices(SECTION) {
        if let Some(num) = section_number(&text[at + SECTION.len()..])
            && !out.contains(&num)
        {
            out.push(num);
        }
    }
    out
}

/// "5.2" from "5.2 hat gezeigt", never a bare "5." or a page.
fn section_number(rest: &str) -> Option<String> {
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
    let num = rest[..end].trim_end_matches('.');
    let ok = !num.is_empty() && num.split('.').all(|p| !p.is_empty() && p.len() <= 3);
    ok.then(|| num.to_string())
}

/// The words that lead a reference and whether the number after them is a page.
const REFS: [(&str, bool); 4] = [(SECTION, false), ("Kapitel ", false), ("S. ", true), ("Seite ", true)];

/// The reference at the start of `rest` (after its word): its length in chars and its spot.
fn reference(rest: &str, page: bool) -> Option<(usize, Spot)> {
    if page {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let n = rest[..digits].parse().ok().filter(|_| digits <= 4)?;
        return Some((digits, Spot::Page(n)));
    }
    section_number(rest).map(|num| (num.chars().count(), Spot::Section(num)))
}

/// A code colour (prose has none, or only bold and italic).
fn coloured(s: Style) -> bool {
    s.fg.is_some_and(|c| c != Color::Reset)
}

/// The clickable words of a prose row. A listing row (it starts with the code bar) has none:
/// its words are code he reads, not values he types.
pub fn tokens(line: &Line) -> Vec<Token> {
    if line.spans.first().is_some_and(|s| s.content.starts_with('▎')) {
        return Vec::new();
    }
    let cells: Vec<(char, Style, usize)> = {
        let mut col = 0;
        let mut v = Vec::new();
        for s in &line.spans {
            for c in s.content.chars() {
                v.push((c, s.style, col));
                col += c.width().unwrap_or(0);
            }
        }
        v
    };
    let text: Vec<char> = cells.iter().map(|c| c.0).collect();
    let end_col = |i: usize| cells.get(i).map_or_else(|| cells.last().map_or(0, |c| c.2 + c.0.width().unwrap_or(0)), |c| c.2);
    let span = |a: usize, b: usize, spot: Spot| Token { col: cells[a].2, width: end_col(b) - cells[a].2, spot, code: false, joined: false };
    let mut out = Vec::new();
    let mut taken = vec![false; cells.len()];
    // "Abschnitt 5.2", "Kapitel 5", "S. 79": the word and the number are one link.
    let mut i = 0;
    while i < text.len() {
        let free = i == 0 || !text[i - 1].is_alphanumeric();
        let hit = REFS.iter().find_map(|(word, page)| {
            let head: Vec<char> = word.chars().collect();
            let rest: String = text.get(i + head.len()..)?.iter().collect();
            let found = free && text[i..].starts_with(&head);
            found.then(|| reference(&rest, *page)).flatten().map(|(n, spot)| (head.len() + n, spot))
        });
        if let Some((len, spot)) = hit {
            taken[i..i + len].iter_mut().for_each(|t| *t = true);
            out.push(span(i, i + len, spot));
            i += len;
            continue;
        }
        i += 1;
    }
    // Inline code: a run of coloured cells, without its blanks at the ends.
    let mut i = 0;
    while i < cells.len() {
        if taken[i] || !coloured(cells[i].1) || text[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut b = i;
        while b < cells.len() && !taken[b] && coloured(cells[b].1) {
            b += 1;
        }
        while b > i && text[b - 1].is_whitespace() {
            b -= 1;
        }
        let word: String = text[i..b].iter().collect();
        taken[i..b].iter_mut().for_each(|t| *t = true);
        out.push(Token { code: true, ..span(i, b, Spot::Copy(word)) });
        i = b;
    }
    // Numbers in the prose: 42, 3.14, 0xff, -1; not a part of a word ("C23", "p1").
    let word_char = |k: usize| text.get(k).is_some_and(|c| c.is_alphanumeric() || *c == '_');
    let mut i = 0;
    while i < cells.len() {
        let starts = text[i].is_ascii_digit() && !taken[i] && (i == 0 || !word_char(i - 1));
        if !starts {
            i += 1;
            continue;
        }
        let a = if i > 0 && text[i - 1] == '-' && (i < 2 || text[i - 2].is_whitespace() || text[i - 2] == '(') && !taken[i - 1] { i - 1 } else { i };
        let hex = text[i] == '0' && text.get(i + 1).is_some_and(|c| *c == 'x' || *c == 'X') && text.get(i + 2).is_some_and(char::is_ascii_hexdigit);
        let mut b = if hex { i + 2 } else { i };
        let digit = |c: &char| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() };
        while b < text.len() && !taken[b] && (digit(&text[b]) || (!hex && text[b] == '.' && text.get(b + 1).is_some_and(char::is_ascii_digit))) {
            b += 1;
        }
        if word_char(b) {
            // "12e", "4a": a part of a word, not a number.
            while word_char(b) {
                b += 1;
            }
            i = b;
            continue;
        }
        let word: String = text[a..b].iter().collect();
        out.push(span(a, b, Spot::Copy(word)));
        i = b;
    }
    out.sort_by_key(|t| t.col);
    out
}

/// Code runs the wrap split over rows become one: a run that ends its row and one that starts
/// the next row (after the indent) copy the whole text, so `Sie sagte: "Heute …"` over two rows
/// is one click (user report: he had to copy each row). The wrap took the blank it broke at, so
/// the parts are joined with a blank when the source text has them so, else without (a cut word).
pub fn join_wrapped(rows: &mut [Vec<Token>], lines: &[Line], source: &str) {
    let source: String = source.split_whitespace().collect::<Vec<_>>().join(" ");
    let text_end = |l: &Line| l.width() - l.spans.iter().flat_map(|s| s.content.chars()).rev().take_while(|c| c.is_whitespace()).count();
    let text_start = |l: &Line| l.spans.iter().flat_map(|s| s.content.chars()).take_while(|c| c.is_whitespace()).count();
    let copy = |t: &Token| match &t.spot {
        Spot::Copy(s) => s.clone(),
        Spot::Section(_) | Spot::Page(_) => String::new(),
    };
    let mut k = 0;
    while k + 1 < rows.len() {
        // A chain of rows: the last token of each row continues on the next row's first.
        let mut chain = vec![k];
        let mut whole = String::new();
        while let Some(&r) = chain.last() {
            let (Some(last), Some(next)) = (rows[r].last(), rows.get(r + 1).and_then(|n| n.first())) else { break };
            let ends = last.code && last.col + last.width >= text_end(&lines[r]);
            let starts = next.code && next.col <= text_start(&lines[r + 1]);
            if !(ends && starts) {
                break;
            }
            if whole.is_empty() {
                whole = copy(last);
            }
            let spaced = format!("{whole} {}", copy(next));
            let tight = format!("{whole}{}", copy(next));
            whole = if !source.contains(&spaced) && source.contains(&tight) { tight } else { spaced };
            chain.push(r + 1);
        }
        if chain.len() > 1 {
            for (i, &r) in chain.iter().enumerate() {
                // A middle row is one token (the run fills it): its first is its last.
                let t = if i == 0 { rows[r].last_mut() } else { rows[r].first_mut() };
                if let Some(t) = t {
                    t.spot = Spot::Copy(whole.clone());
                    t.joined = true;
                }
            }
        }
        k = *chain.last().unwrap_or(&k) + 1;
    }
}

/// `line` with the cells from column `col` on, `width` of them, restyled by `f`.
pub fn restyle(line: Line<'static>, col: usize, width: usize, f: impl Fn(Style) -> Style) -> Line<'static> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut at = 0;
    let push = |out: &mut Vec<Span<'static>>, s: String, style: Style| {
        if s.is_empty() {
            return;
        }
        match out.last_mut() {
            Some(last) if last.style == style => last.content = format!("{}{s}", last.content).into(),
            _ => out.push(Span::styled(s, style)),
        }
    };
    for s in line.spans {
        let (mut inside, mut outside) = (String::new(), String::new());
        let mut cur_in = None;
        for c in s.content.chars() {
            let w = c.width().unwrap_or(0);
            let is_in = at >= col && at < col + width;
            if cur_in.is_some_and(|x| x != is_in) {
                let (text, style) = if cur_in == Some(true) { (std::mem::take(&mut inside), f(s.style)) } else { (std::mem::take(&mut outside), s.style) };
                push(&mut out, text, style);
            }
            cur_in = Some(is_in);
            if is_in { inside.push(c) } else { outside.push(c) }
            at += w;
        }
        push(&mut out, outside, s.style);
        push(&mut out, inside, f(s.style));
    }
    Line { spans: out, ..line }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::Modifier;

    fn words(line: &Line) -> Vec<(usize, usize, Spot)> {
        tokens(line).into_iter().map(|t| (t.col, t.width, t.spot)).collect()
    }

    #[test]
    fn numbers_hex_and_minus_are_words_and_parts_of_words_are_not() {
        let l = Line::from("Mit -1 und 0xFF, also 3.14 Werte; C23 und p1 und 12e nicht.");
        let got: Vec<Spot> = words(&l).into_iter().map(|w| w.2).collect();
        assert_eq!(got, ["-1", "0xFF", "3.14"].map(|s| Spot::Copy(s.into())));
    }

    #[test]
    fn a_section_reference_is_one_link_and_its_number_no_copy() {
        let l = Line::from("vgl. Abschnitt 5.5. Danach 7");
        assert_eq!(words(&l), vec![(5, 13, Spot::Section("5.5".into())), (27, 1, Spot::Copy("7".into()))]);
        assert_eq!(section_refs("Abschnitt 5.2 hat … (vgl. Abschnitt ) und Abschnitt 5.2"), ["5.2"]);
    }

    #[test]
    fn pages_and_chapters_are_links_and_a_word_ending_in_s_is_not() {
        let l = Line::from("Von S. 79 und Seite 91, vgl. Kapitel 5. AUS. 3");
        let got: Vec<Spot> = words(&l).into_iter().map(|w| w.2).collect();
        assert_eq!(got, [Spot::Page(79), Spot::Page(91), Spot::Section("5".into()), Spot::Copy("3".into())]);
        assert_eq!(words(&Line::from("S. 79"))[0].1, 5);
    }

    #[test]
    fn a_coloured_run_is_one_code_token_and_a_listing_row_has_none() {
        let code = Style::default().fg(Color::Cyan);
        let l = Line::from(vec![Span::raw("Typ "), Span::styled("unsigned", code), Span::styled(" ", code), Span::styled("int", code), Span::raw(" ist")]);
        assert_eq!(words(&l), vec![(4, 12, Spot::Copy("unsigned int".into()))]);
        let bold = Line::from(vec![Span::styled("fett", Style::default().add_modifier(Modifier::BOLD))]);
        assert!(words(&bold).is_empty());
        let listing = Line::from(vec![Span::raw("▎ "), Span::styled("1", code), Span::styled(" int x = 5;", code)]);
        assert!(words(&listing).is_empty());
    }

    fn code_line(prose: &str, code: &str, after: &str) -> Line<'static> {
        let c = Style::default().fg(Color::Cyan);
        Line::from(vec![Span::raw(prose.to_string()), Span::styled(code.to_string(), c), Span::raw(after.to_string())])
    }

    fn joined(lines: &[Line<'static>], source: &str) -> Vec<Vec<(String, bool)>> {
        let mut rows: Vec<Vec<Token>> = lines.iter().map(tokens).collect();
        join_wrapped(&mut rows, lines, source);
        rows.into_iter().map(|r| r.into_iter().map(|t| (match t.spot { Spot::Copy(s) | Spot::Section(s) => s, Spot::Page(p) => p.to_string() }, t.joined)).collect()).collect()
    }

    #[test]
    fn a_code_run_split_by_the_wrap_copies_whole_from_either_row() {
        // 04.07a: the string to print runs over two rows (user report: copied row by row).
        let source = "ausgeben: `Sie sagte: \"Heute habe ich noch gar nicht programmiert!\"`";
        let lines = [code_line("ausgeben: ", "Sie sagte: \"Heute habe ich", ""), code_line("", "noch gar nicht programmiert!\"", "")];
        let whole = "Sie sagte: \"Heute habe ich noch gar nicht programmiert!\"".to_string();
        assert_eq!(joined(&lines, source), vec![vec![(whole.clone(), true)], vec![(whole, true)]]);
    }

    #[test]
    fn a_word_cut_by_the_wrap_joins_without_a_blank_and_three_rows_chain() {
        let source = "x `abcdefghijkl` y";
        let lines = [code_line("x ", "abcd", ""), code_line("", "efgh", ""), code_line("", "ijkl", " y")];
        let all = joined(&lines, source);
        assert!(all.iter().all(|r| r[0] == ("abcdefghijkl".to_string(), true)), "{all:?}");
    }

    #[test]
    fn runs_that_do_not_touch_the_break_stay_apart() {
        // The first run stops before the row ends; the second row starts with prose.
        let lines = [code_line("Typ ", "int", " und"), code_line("dann ", "char", "")];
        assert_eq!(joined(&lines, ""), vec![vec![("int".to_string(), false)], vec![("char".to_string(), false)]]);
        // Two numbers across a break are two values, never one.
        let nums = [Line::from("Werte 5"), Line::from("6 und")];
        assert_eq!(joined(&nums, "Werte 5 6 und"), vec![vec![("5".to_string(), false)], vec![("6".to_string(), false)]]);
    }

    #[test]
    fn restyle_touches_only_the_word() {
        let l = Line::from(vec![Span::raw("ab "), Span::raw("cdé f")]);
        let r = restyle(l, 4, 2, |s| s.add_modifier(Modifier::REVERSED));
        let parts: Vec<(String, bool)> = r.spans.iter().map(|s| (s.content.to_string(), s.style.add_modifier.contains(Modifier::REVERSED))).collect();
        assert_eq!(parts, [("ab c".into(), false), ("dé".into(), true), (" f".into(), false)]);
    }
}
