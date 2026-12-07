//! The script markup (see `docs/content-format.md`) as blocks. Pure: text in, blocks out.
//! Text without any markup parses to paragraphs that keep their line breaks, so old content
//! looks exactly as before.

/// One line of a terminal box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermLine {
    /// `user@host:path$ command  # comment`; the prompt keeps its `$ `, the comment its `#`.
    Cmd { prompt: String, command: String, comment: String },
    /// A line without a prompt: what the program printed.
    Output(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `#` (1), `##` (2) or `###` (3). `num` is empty for an unnumbered heading.
    Heading { level: u8, num: String, title: String },
    /// Prose. With markup the lines are joined into one; without, they keep their breaks.
    Para(Vec<String>),
    Bullet(String),
    Code { lines: Vec<String> },
    Term { lines: Vec<TermLine> },
    Table { header: Vec<String>, rows: Vec<Vec<String>> },
    /// A printed page starts here (never shown).
    Page(u32),
    Fig { file: String, caption: String },
    /// An example's own listing sits here.
    Ex(String),
}

/// A block and the 0-based line of the text it starts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub block: Block,
    pub line: usize,
}

/// A heading line: `#`, `##` or `###`, a space, then the text.
fn heading(line: &str) -> Option<Block> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if !(1..=3).contains(&hashes) {
        return None;
    }
    let rest = line[hashes..].strip_prefix(' ')?.trim();
    if rest.is_empty() {
        return None;
    }
    let (num, title) = match rest.split_once(' ') {
        Some((n, t)) if is_number(n) => (n.trim_end_matches('.').to_string(), t.trim().to_string()),
        _ if is_number(rest) => (rest.trim_end_matches('.').to_string(), String::new()),
        _ => (String::new(), rest.to_string()),
    };
    Some(Block::Heading { level: hashes as u8, num, title })
}

/// `4`, `4.5`, `4.5.1` (a trailing dot allowed).
fn is_number(s: &str) -> bool {
    let s = s.trim_end_matches('.');
    !s.is_empty() && s.split('.').all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_table_row(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 2 && t.starts_with('|') && t.ends_with('|')
}

fn is_separator(cells: &[String]) -> bool {
    !cells.is_empty() && cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

fn cells(line: &str) -> Vec<String> {
    let t = line.trim();
    t[1..t.len() - 1].split('|').map(|c| c.trim().to_string()).collect()
}

/// Whether the text uses any of the markup's block syntax.
pub fn has_markup(text: &str) -> bool {
    text.lines().any(|l| {
        let t = l.trim_end();
        heading(t).is_some() || t.starts_with("```") || directive(t).is_some() || is_table_row(t)
    })
}

/// `@page 83`, `@ex 04.05a_main`, `@fig file caption`.
fn directive(line: &str) -> Option<Block> {
    let rest = line.strip_prefix('@')?;
    let (name, arg) = rest.split_once(' ').unwrap_or((rest, ""));
    let arg = arg.trim();
    match name {
        "page" => arg.parse().ok().map(Block::Page),
        "ex" if !arg.is_empty() => Some(Block::Ex(arg.to_string())),
        "fig" if !arg.is_empty() => {
            let (file, caption) = arg.split_once(' ').unwrap_or((arg, ""));
            Some(Block::Fig { file: file.to_string(), caption: caption.trim().to_string() })
        }
        _ => None,
    }
}

/// Splits a terminal line into prompt, command and comment (see the format doc).
pub fn split_term(line: &str) -> TermLine {
    let Some((prompt_end, cmd_start)) = prompt_len(line) else { return TermLine::Output(line.to_string()) };
    let prompt = line[..prompt_end].to_string();
    let rest = &line[cmd_start..];
    let (command, comment) = match comment_at(rest) {
        Some(at) => (rest[..at].trim_end(), rest[at..].trim_start()),
        None => (rest.trim_end(), ""),
    };
    TermLine::Cmd { prompt, command: command.to_string(), comment: comment.to_string() }
}

/// (end of the prompt incl. `$ `, start of the command) when the line starts with
/// `user@host:path$`. The prompt has no spaces before its `$`.
fn prompt_len(line: &str) -> Option<(usize, usize)> {
    let dollar = line.find('$')?;
    let head = &line[..dollar];
    let (user, rest) = head.split_once('@')?;
    let (host, _path) = rest.split_once(':')?;
    if user.is_empty() || host.is_empty() || head.contains(char::is_whitespace) {
        return None;
    }
    let after = &line[dollar + 1..];
    if after.is_empty() {
        return Some((line.len(), line.len()));
    }
    after.starts_with(' ').then_some((dollar + 2, dollar + 2))
}

/// Byte offset of a trailing ` # comment` outside quotes.
fn comment_at(cmd: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut prev = ' ';
    for (i, c) in cmd.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == '#' && prev.is_whitespace() => return Some(i),
            None => {}
        }
        prev = c;
    }
    None
}

/// The blocks of `text`.
pub fn parse(text: &str) -> Vec<Item> {
    if !has_markup(text) {
        return legacy(text);
    }
    let lines: Vec<&str> = text.lines().map(|l| l.trim_end_matches('\r')).collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut para: Option<(usize, Vec<String>)> = None;
    let flush = |para: &mut Option<(usize, Vec<String>)>, out: &mut Vec<Item>| {
        if let Some((line, words)) = para.take() {
            out.push(Item { block: Block::Para(vec![words.join(" ")]), line });
        }
    };
    while i < lines.len() {
        let raw = lines[i];
        let t = raw.trim_end();
        let start = i;
        i += 1;
        if t.trim().is_empty() {
            flush(&mut para, &mut out);
            continue;
        }
        if let Some(fence) = t.trim_start().strip_prefix("```") {
            flush(&mut para, &mut out);
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                body.push(lines[i].trim_end().to_string());
                i += 1;
            }
            i += 1; // the closing fence
            let block = if matches!(fence.trim(), "sh" | "bash" | "shell" | "console" | "term") {
                Block::Term { lines: body.iter().map(|l| split_term(l)).collect() }
            } else {
                Block::Code { lines: body }
            };
            out.push(Item { block, line: start });
            continue;
        }
        if let Some(b) = heading(t).or_else(|| directive(t)) {
            flush(&mut para, &mut out);
            out.push(Item { block: b, line: start });
            continue;
        }
        if is_table_row(t) {
            flush(&mut para, &mut out);
            let mut rows = vec![cells(t)];
            while i < lines.len() && is_table_row(lines[i]) {
                rows.push(cells(lines[i]));
                i += 1;
            }
            let header = rows.remove(0);
            rows.retain(|r| !is_separator(r));
            out.push(Item { block: Block::Table { header, rows }, line: start });
            continue;
        }
        let words = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(item) = words.strip_prefix("• ") {
            flush(&mut para, &mut out);
            out.push(Item { block: Block::Bullet(item.to_string()), line: start });
            continue;
        }
        para.get_or_insert_with(|| (start, Vec::new())).1.push(words);
    }
    flush(&mut para, &mut out);
    out
}

/// Old content: paragraphs separated by blank lines, each keeping its line breaks.
fn legacy(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, Vec<String>)> = None;
    for (n, raw) in text.trim_end().lines().enumerate() {
        if raw.trim().is_empty() {
            if let Some((line, lines)) = cur.take() {
                out.push(Item { block: Block::Para(lines), line });
            }
            continue;
        }
        cur.get_or_insert_with(|| (n, Vec::new())).1.push(raw.to_string());
    }
    if let Some((line, lines)) = cur {
        out.push(Item { block: Block::Para(lines), line });
    }
    out
}

/// A stretch of prose with one inline style (see the format doc, "Inline marks").
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    /// Explicit code (`` `…` ``): shown as code whatever the text looks like.
    pub code: bool,
}

impl Run {
    fn styled(text: String, bold: bool, italic: bool) -> Run {
        Run { text, bold, italic, code: false }
    }
}

/// Splits prose at its inline marks: `**bold**`, `*italic*`, `***both***`, `` `code` ``;
/// `\*` and `` \` `` are the characters themselves. A `*` opens only before a non-space and not
/// after a letter or digit, and closes only after a non-space and not before one, with a star run
/// of the same length. So `*p`, `a * b` and `*p und *q` in prose stay plain, and text without
/// marks is one plain run.
pub fn runs(text: &str) -> Vec<Run> {
    let mut out = Vec::new();
    push_runs(text, false, false, &mut out);
    let mut merged: Vec<Run> = Vec::new();
    for r in out {
        match merged.last_mut() {
            Some(l) if (l.bold, l.italic, l.code) == (r.bold, r.italic, r.code) => l.text += &r.text,
            _ => merged.push(r),
        }
    }
    merged
}

/// The text without its marks (what the reader would copy or search).
pub fn plain(text: &str) -> String {
    runs(text).into_iter().map(|r| r.text).collect()
}

fn star_run(s: &str) -> usize {
    s.bytes().take_while(|&b| b == b'*').count()
}

fn push_runs(text: &str, bold: bool, italic: bool, out: &mut Vec<Run>) {
    let mut cur = String::new();
    let mut i = 0;
    let mut prev: Option<char> = None;
    let flush = |cur: &mut String, out: &mut Vec<Run>| {
        if !cur.is_empty() {
            out.push(Run::styled(std::mem::take(cur), bold, italic));
        }
    };
    while i < text.len() {
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or(' ');
        if c == '\\' && (rest[1..].starts_with('*') || rest[1..].starts_with('`')) {
            cur.push(rest.as_bytes()[1] as char);
            i += 2;
            prev = Some('*');
            continue;
        }
        if c == '`'
            && let Some((body, used)) = code_span(rest)
        {
            flush(&mut cur, out);
            out.push(Run { text: body, bold, italic, code: true });
            i += used;
            prev = Some('`');
            continue;
        }
        if c == '*' {
            let n = star_run(rest);
            let opens = (1..=3).contains(&n) && rest[n..].chars().next().is_some_and(|x| !x.is_whitespace() && x != '*') && !prev.is_some_and(char::is_alphanumeric);
            if opens && let Some(close) = closer(&rest[n..], n) {
                flush(&mut cur, out);
                let (b, it) = (bold || n >= 2, italic || n != 2);
                push_runs(&rest[n..n + close], b, it, out);
                i += n + close + n;
                prev = Some('*');
                continue;
            }
            cur.push_str(&rest[..n]);
            i += n;
            prev = Some('*');
            continue;
        }
        cur.push(c);
        i += c.len_utf8();
        prev = Some(c);
    }
    flush(&mut cur, out);
}

/// Body of a code span at the start of `s` (which starts with a backtick) and its length.
fn code_span(s: &str) -> Option<(String, usize)> {
    let mut body = String::new();
    let mut i = 1;
    while i < s.len() {
        let rest = &s[i..];
        if rest.starts_with("\\`") {
            body.push('`');
            i += 2;
        } else if rest.starts_with('`') {
            return (!body.is_empty()).then_some((body, i + 1));
        } else {
            let c = rest.chars().next()?;
            body.push(c);
            i += c.len_utf8();
        }
    }
    None
}

/// Byte offset in `s` of the star run of exactly `n` that closes an opening of `n` stars.
fn closer(s: &str, n: usize) -> Option<usize> {
    let mut prev: Option<char> = None;
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next()?;
        if c == '\\' && (rest[1..].starts_with('*') || rest[1..].starts_with('`')) {
            i += 2;
            prev = Some('*');
            continue;
        }
        if c == '`'
            && let Some((_, used)) = code_span(rest)
        {
            i += used;
            prev = Some('`');
            continue;
        }
        if c == '*' {
            let run = star_run(rest);
            let after = rest[run..].chars().next();
            if run == n && prev.is_some_and(|p| !p.is_whitespace()) && !after.is_some_and(char::is_alphanumeric) {
                return Some(i);
            }
            i += run;
            prev = Some('*');
            continue;
        }
        prev = Some(c);
        i += c.len_utf8();
    }
    None
}

/// `04.05a_main` → `04.05 a)`; a name without a letter stays as its number.
pub fn label_of(id: &str) -> String {
    let head = id.split('_').next().unwrap_or(id);
    match head.char_indices().last() {
        Some((i, c)) if c.is_ascii_lowercase() && i > 0 => format!("{} {c})", &head[..i]),
        _ => head.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(text: &str) -> Vec<Block> {
        parse(text).into_iter().map(|i| i.block).collect()
    }

    #[test]
    fn headings_of_three_levels() {
        let b = blocks("# 4 Funktionen\n## 4.5 Die Haupt-Funktion main\n## 4.5.1 Unter\n### Aufruf mit Parameter");
        assert_eq!(b[0], Block::Heading { level: 1, num: "4".into(), title: "Funktionen".into() });
        assert_eq!(b[1], Block::Heading { level: 2, num: "4.5".into(), title: "Die Haupt-Funktion main".into() });
        assert_eq!(b[2], Block::Heading { level: 2, num: "4.5.1".into(), title: "Unter".into() });
        assert_eq!(b[3], Block::Heading { level: 3, num: String::new(), title: "Aufruf mit Parameter".into() });
    }

    #[test]
    fn prose_lines_join_and_bullets_stand_alone() {
        let b = blocks("# 1 K\nerste Zeile\nzweite  Zeile\n\n• eins\n• zwei\nweiter");
        assert_eq!(b[1], Block::Para(vec!["erste Zeile zweite Zeile".into()]));
        assert_eq!(b[2], Block::Bullet("eins".into()));
        assert_eq!(b[3], Block::Bullet("zwei".into()));
        assert_eq!(b[4], Block::Para(vec!["weiter".into()]));
    }

    #[test]
    fn code_and_terminal_fences() {
        let b = blocks("```c\nint main(void)\n{\n\treturn 0;\n}\n```\n```sh\nu@h:~/x$ ls -l  # liste\na.out\n```");
        assert_eq!(b[0], Block::Code { lines: vec!["int main(void)".into(), "{".into(), "\treturn 0;".into(), "}".into()] });
        let Block::Term { lines } = &b[1] else { panic!("{:?}", b[1]) };
        assert_eq!(lines[0], TermLine::Cmd { prompt: "u@h:~/x$ ".into(), command: "ls -l".into(), comment: "# liste".into() });
        assert_eq!(lines[1], TermLine::Output("a.out".into()));
    }

    #[test]
    fn an_unclosed_fence_runs_to_the_end() {
        assert_eq!(blocks("```c\nint x;")[0], Block::Code { lines: vec!["int x;".into()] });
    }

    #[test]
    fn tables_with_and_without_separator() {
        let b = blocks("| a | b |\n|---|:-:|\n| 1 | 2 |\n| 3 | 4 |");
        assert_eq!(b[0], Block::Table { header: vec!["a".into(), "b".into()], rows: vec![vec!["1".into(), "2".into()], vec!["3".into(), "4".into()]] });
        let b = blocks("| x |\n| y |");
        assert_eq!(b[0], Block::Table { header: vec!["x".into()], rows: vec![vec!["y".into()]] });
    }

    #[test]
    fn directives() {
        let b = blocks("@page 83\n@ex 04.05a_main\n@fig f-1.png Ein Bild\n@page x");
        assert_eq!(b[0], Block::Page(83));
        assert_eq!(b[1], Block::Ex("04.05a_main".into()));
        assert_eq!(b[2], Block::Fig { file: "f-1.png".into(), caption: "Ein Bild".into() });
        assert_eq!(b[3], Block::Para(vec!["@page x".into()]), "a broken directive is prose");
    }

    #[test]
    fn source_lines_are_kept() {
        let items = parse("# 1 K\n\nText\nmehr\n\n```c\nx\n```\n@page 2");
        let lines: Vec<usize> = items.iter().map(|i| i.line).collect();
        assert_eq!(lines, [0, 2, 5, 8]);
    }

    #[test]
    fn terminal_line_split() {
        let cmd = |p: &str, c: &str, k: &str| TermLine::Cmd { prompt: p.into(), command: c.into(), comment: k.into() };
        assert_eq!(split_term("ab12@lx:~/Code$ clang -o p p.c  # übersetzen"), cmd("ab12@lx:~/Code$ ", "clang -o p p.c", "# übersetzen"));
        assert_eq!(split_term("ab12@lx:~$ echo \"a # b\""), cmd("ab12@lx:~$ ", "echo \"a # b\"", ""), "a # inside quotes is no comment");
        assert_eq!(split_term("ab12@lx:~$ git log#x"), cmd("ab12@lx:~$ ", "git log#x", ""));
        assert_eq!(split_term("ab12@lx:~$"), cmd("ab12@lx:~$", "", ""));
        assert_eq!(split_term("Hallo $ Welt"), TermLine::Output("Hallo $ Welt".into()), "no user@host: output");
        assert_eq!(split_term("a b@c:d$ x"), TermLine::Output("a b@c:d$ x".into()));
        assert_eq!(split_term("Kosten: 5$"), TermLine::Output("Kosten: 5$".into()));
    }

    /// Old content (no markup at all) keeps each line and its paragraphs.
    #[test]
    fn plain_text_is_unchanged() {
        let t = "5.6 Literale\n\nErste Zeile\nzweite Zeile\n• ein Punkt\n\n\nEnde";
        assert!(!has_markup(t));
        assert_eq!(
            blocks(t),
            [
                Block::Para(vec!["5.6 Literale".into()]),
                Block::Para(vec!["Erste Zeile".into(), "zweite Zeile".into(), "• ein Punkt".into()]),
                Block::Para(vec!["Ende".into()]),
            ]
        );
        assert!(!has_markup("Mit #include <stdio.h> und a | b"), "prose with # and | is not markup");
    }

    fn r(text: &str, bold: bool, italic: bool, code: bool) -> Run {
        Run { text: text.into(), bold, italic, code }
    }

    #[test]
    fn marks_make_runs() {
        assert_eq!(runs("a **fett** b *kursiv* c `x+1` d"), [
            r("a ", false, false, false),
            r("fett", true, false, false),
            r(" b ", false, false, false),
            r("kursiv", false, true, false),
            r(" c ", false, false, false),
            r("x+1", false, false, true),
            r(" d", false, false, false),
        ]);
        assert_eq!(runs("***beides***"), [r("beides", true, true, false)]);
    }

    #[test]
    fn marks_nest() {
        assert_eq!(runs("**a *b* c**"), [r("a ", true, false, false), r("b", true, true, false), r(" c", true, false, false)]);
        assert_eq!(runs("*a **b** c*"), [r("a ", false, true, false), r("b", true, true, false), r(" c", false, true, false)]);
        assert_eq!(runs("**`main`**"), [r("main", true, false, true)]);
    }

    /// C in prose is no emphasis: a pointer, a product, two dereferences, a lone star.
    #[test]
    fn c_stars_in_prose_stay_literal() {
        for t in ["Zeiger *p zeigt", "a * b * c", "*p = *q;", "x*y*z", "int *p, *q;", "Ende *", "** x", "a ** b", "5*3 und 4*2"] {
            assert_eq!(runs(t), [r(t, false, false, false)], "{t}");
        }
    }

    #[test]
    fn escapes_give_the_character() {
        assert_eq!(runs(r"\*p und \`x\`"), [r("*p und `x`", false, false, false)]);
        assert_eq!(runs(r"**\*p**"), [r("*p", true, false, false)]);
        assert_eq!(runs(r"`a\`b`"), [r("a`b", false, false, true)]);
        assert_eq!(runs(r"Pfad \\* x"), [r(r"Pfad \* x", false, false, false)], "an escaped backslash needs no escape of its own");
        assert_eq!(runs(r"`*p`"), [r("*p", false, false, true)], "stars inside code are literal");
        assert_eq!(plain("a **b** `c` \\*d"), "a b c *d");
    }

    #[test]
    fn unmatched_marks_are_text() {
        assert_eq!(runs("ein `Backtick"), [r("ein `Backtick", false, false, false)]);
        assert_eq!(runs("**offen"), [r("**offen", false, false, false)]);
    }

    #[test]
    fn labels_from_ids() {
        assert_eq!(label_of("04.05a_main"), "04.05 a)");
        assert_eq!(label_of("10.02_x"), "10.02");
    }
}
