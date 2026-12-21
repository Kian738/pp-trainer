//! The result panel's text: output, his prediction, warnings, what the script says.
//! Built as styled lines, wrapped to the panel width; scrolling is the panel's business.

use super::blocks::Action;
use super::wrap::wrap_line;
use super::{bold, dim};
use crate::app::{App, FileResult};
use crate::compare::Comparison;
use crate::content::Content;
use crate::diag::{Diag, Kind};
use crate::diff::{self, Diff, Side};
use crate::write_task::{self, Check};
use crate::exec::{Outcome, Ran, TIMEOUT};
use crate::words;
use crate::present::{self, crash_text, omitted_note, reads_stdin, strip_paths, visible_controls};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// Lines of output shown; the rest is counted in the dim `… N Zeilen weggelassen`.
const MAX_LINES: usize = 500;

fn red() -> Style {
    Style::default().fg(Color::Red)
}

fn yellow() -> Style {
    Style::default().fg(Color::Yellow)
}

fn green_bold() -> Style {
    Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)
}

/// From the first differing character on: what the reference has there.
fn want_mark() -> Style {
    green_bold().add_modifier(Modifier::UNDERLINED)
}

/// From the first differing character on: what the output has there.
fn got_mark() -> Style {
    red().add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
}

/// `text` as a line, marked in `style` from char column `from` on. With `bar`, text that is
/// missing at the end of the line is shown as a red `▏` where it should go.
fn marked(text: &str, from: Option<usize>, style: Style, bar: bool) -> Line<'static> {
    let Some(col) = from else { return Line::from(visible_controls(text)) };
    let (head, tail) = diff::split_at_col(text, col);
    let mut spans = vec![Span::raw(visible_controls(head))];
    if !tail.is_empty() {
        spans.push(Span::styled(visible_controls(tail), style));
    } else if bar {
        spans.push(Span::styled("▏", got_mark()));
    }
    Line::from(spans)
}

/// The first difference of a write task's output against its reference.
fn write_diff(app: &App, stdout: &str) -> Option<Diff> {
    if !app.is_write() {
        return None;
    }
    diff::first_difference(&app.reference()?, stdout)
}

/// Everything below the panel's top, wrapped to `width`.
/// Plus the rows a click acts on (index into the returned lines). A wrapped diag is clickable on
/// its first row only.
pub fn lines(app: &App, r: &FileResult, file: &str, width: usize) -> (Vec<Line<'static>>, Vec<(usize, Action)>) {
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut acts: Vec<(usize, Action)> = Vec::new();
    let kind = app.kind();
    super::kinds::head(&mut out, app, &kind, r);
    body(&mut out, &mut acts, app, r, true);
    super::kinds::tail(&mut out, &kind, r);
    // The script's output per file is no reference for a chain, an exit code or a build error.
    if app.kind_has_reference() {
        script(&mut out, app.content.as_ref(), file, r.outcome.run.as_ref().filter(|_| r.outcome.compiled()).map(|x| x.stdout.as_str()));
    }
    let mut pending = acts.into_iter().peekable();
    let (mut wrapped, mut rows) = (Vec::new(), Vec::new());
    for (i, l) in out.into_iter().enumerate() {
        if let Some((_, a)) = pending.next_if(|(at, _)| *at == i) {
            rows.push((wrapped.len(), a));
        }
        wrapped.extend(wrap_line(l, width));
    }
    (wrapped, rows)
}

/// The output of a "what if" run (a dragged number): what the program printed or why it did not
/// build, nothing about his prediction.
pub fn variant_lines(app: &App, outcome: &Outcome, width: usize) -> (Vec<Line<'static>>, Vec<(usize, Action)>) {
    let r = FileResult { outcome: outcome.clone(), prediction: String::new(), comparison: None, from_save: false, stdin: None, args: vec![] };
    let (mut out, mut acts) = (Vec::new(), Vec::new());
    body(&mut out, &mut acts, app, &r, false);
    let (mut wrapped, mut rows) = (Vec::new(), Vec::new());
    let mut pending = acts.drain(..).peekable();
    for (i, l) in out.into_iter().enumerate() {
        if let Some((_, a)) = pending.next_if(|(at, _)| *at == i) {
            rows.push((wrapped.len(), a));
        }
        wrapped.extend(wrap_line(l, width));
    }
    (wrapped, rows)
}

/// Where Enter goes on a build that did not compile: the first error that names a line.
/// `None` for link errors, a problem before the build, or a build that passed.
pub fn first_error(o: &Outcome) -> Option<&Diag> {
    if o.problem.is_some() || o.compiled() || o.explained.is_some() {
        return None;
    }
    if o.raw_error.as_deref().is_some_and(|raw| !present::link_issues(raw).is_empty()) {
        return None;
    }
    distinct(&o.diags, Kind::Error).into_iter().next()
}

fn section(lines: &mut Vec<Line<'static>>, title: &str, right: Option<Span<'static>>) {
    if !lines.is_empty() {
        lines.push(Line::default());
    }
    let mut spans = vec![Span::styled(title.to_string(), bold())];
    if let Some(r) = right {
        spans.push(Span::raw("   "));
        spans.push(r);
    }
    lines.push(Line::from(spans));
}

/// `summary`: the rows of what was checked and the references; not for a dragged number's run.
fn body(lines: &mut Vec<Line<'static>>, acts: &mut Vec<(usize, Action)>, app: &App, r: &FileResult, summary: bool) {
    let o: &Outcome = &r.outcome;
    if let Some(p) = &o.problem {
        section(lines, "Ging nicht", None);
        lines.push(Line::from(Span::styled(strip_paths(p), red())));
        return;
    }
    if !o.compiled() {
        failed_build(lines, acts, app, o);
        return;
    }
    let Some(run) = &o.run else { return };
    let diff = write_diff(app, &run.stdout);
    // His output against the script's, for a kind the script's output is a reference for.
    let script_same = app
        .file_name()
        .filter(|_| !app.is_write() && app.kind_has_reference())
        .and_then(|f| app.content.as_ref().and_then(|c| expected(c, f)))
        .map(|want| normalized(want) == normalized(&run.stdout));
    // What was checked, on top; a dragged number's run is no attempt and has none.
    if summary {
        lines.extend(super::verdict::rows(app, r, &run.stdout, diff.as_ref(), script_same));
    }
    section(lines, words::OUTPUT, Some(exit_span(run)));
    if !r.args.is_empty() {
        lines.push(Line::from(Span::styled(command_line(&r.args), dim())));
    }
    match r.stdin.as_deref() {
        // The input he gave, dim, above what the program printed.
        Some(given) => lines.push(Line::from(Span::styled(format!("Eingabe: {}", given.trim_end_matches('\n')), dim()))),
        None if reads_stdin(&app.code) => lines.push(Line::from(Span::styled(STDIN_NOTE, yellow()))),
        None => {}
    }
    output(lines, run, r.comparison.as_ref(), diff.as_ref());
    if !run.stderr.trim().is_empty() {
        lines.extend(run.stderr.lines().map(|l| Line::from(Span::styled(visible_controls(&strip_paths(l)), red()))));
    }
    if let Some(c) = &r.comparison {
        section(lines, words::YOUR_PREDICTION, None);
        lines.extend(rows(prediction_spans(&r.prediction, &c.predicted)));
    }
    if app.is_write() && summary {
        write_reference(lines, app.reference().as_deref(), &run.stdout, diff.as_ref(), app.reference_is_solution());
        super::solution::section(lines, app);
    }
    compiler(lines, acts, app.compiler_open(), &o.diags);
}

/// A write task whose output differs from its reference: the reference, the first difference
/// marked from its first character on (the `Ausgabe` row on top says where). `from_solution`:
/// the reference is what the official solution printed, and the title says so.
fn write_reference(lines: &mut Vec<Line<'static>>, reference: Option<&str>, stdout: &str, diff: Option<&Diff>, from_solution: bool) {
    match write_task::check(reference, stdout) {
        Check::NoReference | Check::Match => {}
        Check::Differs { want, .. } => {
            let title = if from_solution { words::OUTPUT_OF_SOLUTION } else { words::OUTPUT_IN_SCRIPT };
            section(lines, title, None);
            if diff.is_some_and(|d| d.whitespace_only) {
                lines.push(Line::from(Span::styled("nur Leerzeichen anders", dim())));
            }
            lines.extend(want.lines().enumerate().map(|(i, l)| marked(l, diff.and_then(|d| d.mark_from(i, Side::Reference)), want_mark(), false)));
        }
    }
}

/// The call as he would type it: `./p eins zwei` (an argument with a space is quoted).
pub(crate) fn command_line(args: &[String]) -> String {
    let mut s = String::from("./p");
    for a in args {
        s.push(' ');
        if a.is_empty() || a.contains(char::is_whitespace) {
            s.push_str(&format!("\"{a}\""));
        } else {
            s.push_str(a);
        }
    }
    s
}

/// Above the output of a program that reads stdin: pp gives it none, so its values are junk.
const STDIN_NOTE: &str = "liest Eingabe (scanf) – pp gibt keine Eingabe, die Werte sind zufällig";

fn failed_build(lines: &mut Vec<Line<'static>>, acts: &mut Vec<(usize, Action)>, app: &App, o: &Outcome) {
    let links = o.raw_error.as_deref().map(present::link_issues).unwrap_or_default();
    // The old-compiler line sits first, under the section title, above the raw errors.
    let hint = |lines: &mut Vec<Line<'static>>| {
        if let Some(h) = &o.hint {
            lines.push(Line::from(Span::styled(h.clone(), yellow())));
        }
    };
    if let Some(why) = &o.explained {
        section(lines, "Verlinkt nicht", None);
        lines.push(Line::from(Span::styled(why.clone(), red())));
        if let Some(raw) = &o.raw_error {
            lines.extend(present::raw_lines(raw).into_iter().map(|l| Line::from(Span::styled(l, dim()))));
        }
    } else if !links.is_empty() {
        section(lines, "Verlinkt nicht", None);
        lines.extend(links.iter().map(|i| Line::from(Span::styled(i.text(), red()))));
    } else {
        section(lines, "Kompiliert nicht", None);
        hint(lines);
        diags(lines, acts, &o.diags, Kind::Error, usize::MAX);
        if let Some(raw) = &o.raw_error {
            lines.extend(present::raw_lines(raw).into_iter().map(|l| Line::from(Span::styled(l, dim()))));
        }
    }
    compiler(lines, acts, app.compiler_open(), &o.diags);
}

fn exit_span(run: &Ran) -> Span<'static> {
    match run.code {
        Some(0) => Span::styled(format!("Exit 0 · {} ms", run.millis), dim()),
        Some(c) => match crash_text(c) {
            Some(t) => Span::styled(format!("{t} · {} ms", run.millis), red()),
            None => Span::styled(format!("Exit {c} · {} ms", run.millis), yellow()),
        },
        None => Span::styled(format!("nach {} s gestoppt", TIMEOUT.as_secs()), yellow()),
    }
}

/// The real output; words he did not predict are underlined in yellow, and the first line that
/// differs from a write task's reference is red from its first differing character on. The
/// marks are byte ranges of the raw text, so control characters are made visible per piece.
fn output(lines: &mut Vec<Line<'static>>, run: &Ran, cmp: Option<&Comparison>, diff: Option<&Diff>) {
    if run.stdout.is_empty() {
        lines.push(Line::from(Span::styled("(keine Ausgabe)", dim())));
        return;
    }
    let miss = yellow().add_modifier(Modifier::UNDERLINED | Modifier::BOLD);
    let total = run.stdout.lines().count();
    for (i, text) in run.stdout.lines().take(MAX_LINES).enumerate() {
        if let Some(col) = diff.and_then(|d| d.mark_from(i, Side::Output)) {
            lines.push(marked(text, Some(col), got_mark(), true));
            continue;
        }
        let mut spans = Vec::new();
        let mut at = 0;
        for w in cmp.into_iter().flat_map(|c| c.actual.iter()).filter(|w| w.line == i && !w.hit) {
            spans.push(Span::raw(visible_controls(&text[at..w.start])));
            spans.push(Span::styled(visible_controls(&text[w.start..w.end]), miss));
            at = w.end;
        }
        spans.push(Span::raw(visible_controls(&text[at..])));
        lines.push(Line::from(spans));
    }
    let omitted = run.omitted + total.saturating_sub(MAX_LINES);
    if omitted > 0 {
        lines.push(Line::from(Span::styled(omitted_note(omitted), dim())));
    }
    if !run.stdout.ends_with('\n') && omitted == 0 {
        lines.push(Line::from(Span::styled("(ohne Zeilenumbruch am Ende)", dim())));
    }
}

/// Spans broken into rows where his text has a line break (Shift+Enter in the field).
fn rows(spans: Vec<Span<'static>>) -> Vec<Line<'static>> {
    let mut out = vec![Line::default()];
    for s in spans {
        for (k, part) in s.content.split('\n').enumerate() {
            if k > 0 {
                out.push(Line::default());
            }
            if !part.is_empty() {
                out.last_mut().unwrap().spans.push(Span::styled(part.to_string(), s.style));
            }
        }
    }
    out
}

/// His words as he typed them, spaces kept; each word green when it appears in the output.
fn prediction_spans(text: &str, words: &[(String, bool)]) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    let mut seen = 0;
    let mut buf = String::new();
    let mut in_word = false;
    let mut flush = |buf: &mut String, word: bool, out: &mut Vec<Span<'static>>| {
        if buf.is_empty() {
            return;
        }
        let text = std::mem::take(buf);
        if word {
            let hit = words.get(seen).is_none_or(|w| w.1);
            seen += 1;
            let st = if hit { Style::default().fg(Color::Green) } else { red().add_modifier(Modifier::CROSSED_OUT) };
            out.push(Span::styled(text, st));
        } else {
            out.push(Span::raw(text));
        }
    };
    for c in text.chars() {
        if c.is_whitespace() == in_word {
            flush(&mut buf, in_word, &mut out);
            in_word = !in_word;
        }
        buf.push(c);
    }
    flush(&mut buf, in_word, &mut out);
    out
}

/// The warnings, apart from the output and dim: `Compiler · 1 Warnung` and the warning. With
/// more than one, the first only until a click on the row (`▸`/`▾`) shows them all.
fn compiler(lines: &mut Vec<Line<'static>>, acts: &mut Vec<(usize, Action)>, open: bool, all: &[Diag]) {
    let n = distinct(all, Kind::Warning).len();
    if n == 0 {
        return;
    }
    if !lines.is_empty() {
        lines.push(Line::default());
    }
    let title = format!("{} · {}", words::COMPILER, words::warnings(n));
    if n > 1 {
        acts.push((lines.len(), Action::Compiler));
        let arrow = if open { "▾ " } else { "▸ " };
        lines.push(Line::from(vec![Span::styled(arrow, dim()), Span::styled(title, dim())]));
    } else {
        lines.push(Line::from(Span::styled(title, dim())));
    }
    let shown = if open { n } else { 1 };
    diags(lines, acts, all, Kind::Warning, shown);
}

/// gcc repeats a warning for every use; each distinct one is shown once.
fn distinct(all: &[Diag], kind: Kind) -> Vec<&Diag> {
    let mut out: Vec<&Diag> = Vec::new();
    for d in all.iter().filter(|d| d.kind == kind) {
        if !out.iter().any(|o| o.line == d.line && o.message == d.message && o.flag == d.flag) {
            out.push(d);
        }
    }
    out
}

fn diags(lines: &mut Vec<Line<'static>>, acts: &mut Vec<(usize, Action)>, all: &[Diag], kind: Kind, max: usize) {
    let (color, text) = if kind == Kind::Error { (red(), Style::default()) } else { (yellow(), dim()) };
    for d in distinct(all, kind).into_iter().take(max) {
        let mut spans = vec![Span::styled(format!("Z. {}  ", d.line), color), Span::styled(strip_paths(&d.message), text)];
        if let Some(fl) = &d.flag {
            spans.push(Span::styled(format!("  {fl}"), dim()));
        }
        acts.push((lines.len(), Action::Goto { line: d.line, col: d.col }));
        lines.push(Line::from(spans));
    }
}

/// Output without trailing blanks, so gcc and clang runs compare on content.
pub fn normalized(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.lines().map(str::trim_end).collect();
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v
}

/// What the script printed for `file`, when it printed anything.
fn expected<'a>(c: &'a Content, file: &str) -> Option<&'a str> {
    c.expected.get(file).map(String::as_str).filter(|w| !w.trim().is_empty())
}

/// What the script printed, when his output differs; left out when the content has nothing
/// for this file.
fn script(lines: &mut Vec<Line<'static>>, c: Option<&Content>, file: &str, stdout: Option<&str>) {
    let Some(c) = c else { return };
    if let (Some(want), Some(out)) = (expected(c, file), stdout)
        && normalized(want) != normalized(out)
    {
        lines.push(Line::default());
        lines.push(Line::from(Span::styled(words::OUTPUT_IN_SCRIPT, dim())));
        let diff = diff::first_difference(want, out);
        lines.extend(want.lines().enumerate().map(|(i, l)| marked(l, diff.and_then(|d| d.mark_from(i, Side::Reference)), want_mark(), false)));
    }
    // The explanation is in the task panel (see `App::tips_revealed`).
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_call_reads_like_the_terminal() {
        let a = |v: &[&str]| super::command_line(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["eins", "zwei"]), "./p eins zwei");
        assert_eq!(a(&["a b", ""]), "./p \"a b\" \"\"");
        assert_eq!(a(&[]), "./p");
    }

    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines.iter().map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
    }

    fn content(expected: &str, explain: &str) -> Content {
        let mut c = Content { explain: explain.into(), ..Content::default() };
        c.expected.insert("p.c".into(), expected.into());
        c
    }

    #[test]
    fn the_script_part_says_only_what_there_is() {
        let mut l = Vec::new();
        script(&mut l, Some(&content("", "")), "p.c", Some("x\n"));
        assert!(l.is_empty(), "empty expected and empty explain: nothing");
        script(&mut l, Some(&content("  \n", "Warum.")), "p.c", Some("x\n"));
        assert!(l.is_empty(), "blank expected counts as absent, the explanation is in the task panel");
        let mut l = Vec::new();
        script(&mut l, Some(&content("a: 1  \n\n", "")), "p.c", Some("a: 1\n"));
        assert!(l.is_empty(), "a match is shown under the output, not here");
        let mut l = Vec::new();
        script(&mut l, Some(&content("a: 1", "")), "p.c", Some("a: 2\n"));
        assert_eq!(text(&l), ["", "Ausgabe im Skript", "a: 1"]);
        let mut l = Vec::new();
        script(&mut l, Some(&content("a: 1", "")), "q.c", Some("a: 2\n"));
        assert!(l.is_empty(), "no entry for this file");
    }

    #[test]
    fn the_prediction_keeps_his_spaces() {
        let words = vec![("a".to_string(), true), ("b".to_string(), false), ("c".to_string(), true)];
        let spans = prediction_spans("a  b c", &words);
        let t: Vec<&str> = spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(t, ["a", "  ", "b", " ", "c"]);
        assert_eq!(spans[0].style.fg, Some(Color::Green));
        assert_eq!(spans[2].style.fg, Some(Color::Red));
    }

    #[test]
    fn a_prediction_of_two_lines_is_shown_as_two_rows() {
        let words = vec![("1".to_string(), true), ("2".to_string(), false)];
        let l = rows(prediction_spans("1\n2", &words));
        assert_eq!(text(&l), ["1", "2"]);
        assert_eq!(l[1].spans[0].style.fg, Some(Color::Red));
    }

    #[test]
    fn repeated_warnings_are_shown_once() {
        let w = Diag { kind: Kind::Warning, line: 3, col: 1, message: "unused".into(), file: String::new(), flag: Some("-Wunused".into()) };
        let mut l = Vec::new();
        compiler(&mut l, &mut Vec::new(), false, &[w.clone(), w.clone(), Diag { col: 9, ..w.clone() }]);
        assert_eq!(text(&l), ["Compiler · 1 Warnung", "Z. 3  unused  -Wunused"], "same line and message, other column: one");
    }

    /// The warnings are apart from the output and dim; of several only the first until a click.
    #[test]
    fn several_warnings_fold_into_the_compiler_row_and_a_click_opens_them() {
        let w = Diag { kind: Kind::Warning, line: 3, col: 1, message: "unused".into(), file: String::new(), flag: None };
        let all = [w.clone(), Diag { line: 7, message: "overflow".into(), ..w.clone() }];
        let (mut l, mut acts) = (vec![Line::from("x")], Vec::new());
        compiler(&mut l, &mut acts, false, &all);
        assert_eq!(text(&l), ["x", "", "▸ Compiler · 2 Warnungen", "Z. 3  unused"]);
        assert!(matches!(acts[0], (2, Action::Compiler)), "{acts:?}");
        assert!(l[3].spans[1].style.add_modifier.contains(Modifier::DIM), "the message is dim");
        let (mut l, mut acts) = (Vec::new(), Vec::new());
        compiler(&mut l, &mut acts, true, &all);
        assert_eq!(text(&l), ["▾ Compiler · 2 Warnungen", "Z. 3  unused", "Z. 7  overflow"]);
    }
}
