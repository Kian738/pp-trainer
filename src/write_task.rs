//! Write tasks: examples where he writes code (a gap, a `// soll:` comment, or a task that asks
//! for code) instead of predicting the output. The output is checked against a reference.
//! Pure logic; the screens and the editor are wired in `app` and `ui`.

use crate::catalog;

/// Phrases that ask for code. Matched in lower case against the task's last paragraph only:
/// the chapter intros above it contain such words too.
const ASKS_FOR_CODE: &[&str] = &[
    "geben sie den code",
    // 05.06i "Geben Sie dann den Code an, mit dem Sie …".
    "den code an",
    "geben sie in zeile",
    "schreiben sie",
    "ergänzen sie",
    "implementieren sie",
    "programmieren sie",
    "erstellen sie",
    "ändern sie",
    "beenden sie",
    "kommentieren sie",
    "fügen sie",
    "vervollständigen sie",
    "erweitern sie",
    "passen sie",
    "deklarieren sie",
    "definieren sie",
    "verwenden sie",
    "wandeln sie",
];

/// True when the example asks him to write code rather than to predict its output.
pub fn is_write_task(code: &str, task: &str) -> bool {
    catalog::is_gap(code) || soll_line(code).is_some() || asks_for_code(last_paragraph(task))
}

/// The last paragraph of `task` (paragraphs are separated by blank lines), trimmed. Directive
/// paragraphs (`@page 83`, `@fig …`) are not text: the one above them counts.
pub fn last_paragraph(task: &str) -> &str {
    let mut text = task.trim_end();
    loop {
        let mut start = 0;
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            if line.trim().is_empty() {
                start = offset + line.len();
            }
            offset += line.len();
        }
        let para = text[start..].trim();
        if para.is_empty() || !para.lines().all(|l| l.trim_start().starts_with('@')) || start == 0 {
            return para;
        }
        text = text[..start].trim_end();
    }
}

pub(crate) fn asks_for_code(paragraph: &str) -> bool {
    let lower = paragraph.to_lowercase();
    ASKS_FOR_CODE.iter().any(|p| lower.contains(p)) || prints_something(&lower)
}

/// "Geben Sie die Zahl 123 hexadezimal aus": a sentence that starts with "geben sie" and ends
/// with "aus" asks for a `printf`.
fn prints_something(lower: &str) -> bool {
    lower.split(['.', '?', '!', ':']).any(|s| {
        let s = s.trim();
        s.contains("geben sie") && s.split_whitespace().last() == Some("aus")
    })
}

/// The text after `soll:` in a comment, for every line that has one (not empty).
pub fn soll_texts(code: &str) -> Vec<String> {
    code.lines().filter_map(soll_text).collect()
}

fn soll_text(line: &str) -> Option<String> {
    let at = line.find("soll:")?;
    let before = &line[..at];
    if !before.contains("//") && !before.contains("/*") {
        return None;
    }
    let text = line[at + "soll:".len()..].replace("*/", "");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// 1-based line of the first `soll:` comment.
pub fn soll_line(code: &str) -> Option<usize> {
    code.lines().position(|l| soll_text(l).is_some()).map(|i| i + 1)
}

/// What the output must be: the `soll:` texts line by line, else the script's `expected` for
/// this file. `None` when neither exists: then he grades by himself.
pub fn reference(code: &str, expected: Option<&str>) -> Option<String> {
    let soll = soll_texts(code);
    if !soll.is_empty() {
        return Some(soll.join("\n"));
    }
    expected.filter(|e| !e.trim().is_empty()).map(str::to_string)
}

/// The line to put the cursor on in the editor: the gap, else the first `soll:` comment, else
/// the first line of `main`'s body.
pub fn edit_line(code: &str) -> usize {
    catalog::gap_line(code).or_else(|| soll_line(code)).or_else(|| catalog::main_body_line(code)).unwrap_or(1)
}

/// The result of a write task against its reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Check {
    /// No reference: the output is shown and he grades it.
    NoReference,
    Match,
    /// The first line (1-based) that differs; `want` is the whole reference.
    Differs { line: usize, want: String },
}

/// Compares output and reference line by line, ignoring trailing spaces and blank lines at the
/// end, as the script's `expected` is compared.
pub fn check(reference: Option<&str>, output: &str) -> Check {
    let Some(want) = reference else { return Check::NoReference };
    let (a, b) = (normalized(want), normalized(output));
    if a == b {
        return Check::Match;
    }
    let line = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)).map_or(1, |i| i + 1);
    Check::Differs { line, want: want.trim_end().to_string() }
}

pub(crate) fn normalized(s: &str) -> Vec<&str> {
    let mut v: Vec<&str> = s.lines().map(str::trim_end).collect();
    while v.last().is_some_and(|l| l.is_empty()) {
        v.pop();
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const PI: &str = "#include <stdio.h>\n\nint main()\n{\n\n\tprintf(\"pi: %.15lf\\n\", pi); // soll: pi: 3.141592653589793\n}";

    #[test]
    fn the_last_paragraph_is_the_one_before_the_code() {
        assert_eq!(last_paragraph("a\n\nb\n\nc"), "c");
        assert_eq!(last_paragraph("a\n \nb \n"), "b");
        assert_eq!(last_paragraph("nur einer"), "nur einer");
        assert_eq!(last_paragraph(""), "");
        // 04.05a: the page marker below the task is not the task.
        assert_eq!(last_paragraph("Intro\n\nb) Erstellen Sie nun eine main-Funktion.\n\n@page 83"), "b) Erstellen Sie nun eine main-Funktion.");
        assert_eq!(last_paragraph("@page 1"), "@page 1");
    }

    #[test]
    fn new_phrasings_ask_for_code() {
        let code = "int main(){return 0;}";
        for task in [
            "a) Geben Sie in Zeile 8 die korrekte Längenangabe an.",                     // 04.06l
            "b) Geben Sie die Datenwortbreite sowie den Wert der Variable a wie nachfolgend angegeben aus.", // 04.06m
            "c) Geben Sie die Zahl 123 hexadezimal mit führemdem “0x” aus.",            // 04.06u
            "a) Kommentieren Sie dann die Zeilen 5 - 8 aus.",                            // 04.08a
            "a) Verändern Sie nachfolgend abgebildeten Code so, dass Sie a und b umwandeln.", // 05.07e
            "a) Beenden Sie das nachfolgende Programm mit dem Rückgabewert 0.",          // 04.05b
            "Vervollständigen Sie den Code.",
            "b) Fügen Sie nun die ermittelte Deklaration ein.",
        ] {
            assert!(is_write_task(code, task), "{task}");
        }
        assert!(!is_write_task(code, "Was gibt das Programm aus?"), "a question is not an order");
        assert!(!is_write_task(code, "Übersetzen Sie den nachfolgenden Code und führen Sie ihn aus."));
    }

    #[test]
    fn a_task_that_asks_for_code_is_a_write_task() {
        let task = "Die Konstante entspricht der Bitkombination.\n\nc) Geben Sie den Code an, mit dem Sie die Variable pi definieren.";
        assert!(is_write_task("int main()\n{\n}", task));
        // Only the last paragraph counts: an intro that asks for code does not make a predict task.
        let intro = "Schreiben Sie ein Programm, das alles tut.\n\nWas gibt das Programm aus?";
        assert!(!is_write_task("int main(){return 0;}", intro));
        assert!(is_write_task("int main(){return 0;}", "Ergänzen Sie die Zeile."));
        assert!(is_write_task("int main(){return 0;}", "Implementieren Sie die Funktion."));
        assert!(is_write_task("int main(){return 0;}", "Programmieren Sie das Beispiel."));
        // 04.05a: "b) Erstellen Sie nun im Code-Editor eine main-Funktion"
        assert!(is_write_task("int main(){return 0;}", "b) Erstellen Sie nun eine main-Funktion."));
        assert!(!is_write_task("int main(){return 0;}", "Was gibt es aus?"));
    }

    #[test]
    fn a_soll_comment_makes_a_write_task_with_its_reference() {
        assert!(is_write_task(PI, ""));
        assert_eq!(soll_texts(PI), ["pi: 3.141592653589793"]);
        assert_eq!(soll_line(PI), Some(6));
        assert_eq!(reference(PI, Some("x")).as_deref(), Some("pi: 3.141592653589793"), "soll beats expected");
        let two = "// soll: a\nx\n/* soll: b */";
        assert_eq!(reference(two, None).as_deref(), Some("a\nb"), "several soll lines join");
        assert_eq!(soll_line("printf(\"soll: x\");"), None, "not in a comment");
        assert_eq!(soll_line("// soll:"), None, "empty soll is no reference");
    }

    #[test]
    fn without_soll_the_script_output_is_the_reference() {
        assert_eq!(reference("int main(){}", Some("a: 1\n")).as_deref(), Some("a: 1\n"));
        assert_eq!(reference("int main(){}", Some("  \n")), None);
        assert_eq!(reference("int main(){}", None), None);
    }

    #[test]
    fn the_editor_opens_at_the_gap_then_soll_then_main() {
        assert_eq!(edit_line("#include <stdio.h>\n// ToDo: x\nint main(void) {\n}\n"), 2, "gap first");
        assert_eq!(edit_line(PI), 6, "then the soll line");
        assert_eq!(edit_line("#include <stdio.h>\n\nint main()\n{\n\tprintf(\"x\");\n}\n"), 5, "first line of main's body");
        assert_eq!(edit_line("int x;\n"), 1, "nothing to point at");
    }

    /// Scratch check, not a guard: `cargo test scan_course -- --ignored --nocapture` lists every
    /// example with its kind. Reads the course and the content folder, writes nothing.
    #[test]
    #[ignore]
    fn scan_course_write_tasks() {
        use crate::catalog::{FsSource, Source, scan};
        use crate::content::{ContentSource, FsContent};
        use std::path::PathBuf;
        let src = FsSource::new(r"F:\Coding\Programmierpraktikum");
        let content = FsContent { dirs: vec![PathBuf::from(r"F:\Coding\pp-trainer\content")] };
        let examples = scan(&src).unwrap();
        let mut writes = 0;
        for e in &examples {
            let task = content.get(&e.name).map(|c| c.task).unwrap_or_default();
            let codes: Vec<String> = e.files.iter().filter_map(|f| src.read(&e.name, f).ok()).collect();
            let kind = if codes.iter().any(|c| is_write_task(c, &task)) {
                writes += 1;
                "SCHREIBEN"
            } else {
                "vorhersagen"
            };
            let why = codes
                .iter()
                .map(|c| {
                    let mut r = Vec::new();
                    if catalog::is_gap(c) {
                        r.push("gap");
                    }
                    if soll_line(c).is_some() {
                        r.push("soll");
                    }
                    if asks_for_code(last_paragraph(&task)) {
                        r.push("task");
                    }
                    r.join("+")
                })
                .collect::<Vec<_>>()
                .join("|");
            let has_task = if task.is_empty() { "no-json" } else { "" };
            println!("{kind:12} {:<34} {why} {has_task}", e.name);
        }
        println!("write tasks: {writes} of {}", examples.len());
    }

    #[test]
    fn the_check_compares_trimmed_lines() {
        assert_eq!(check(Some("pi: 3.14 \n\n"), "pi: 3.14\n"), Check::Match);
        assert_eq!(check(None, "anything"), Check::NoReference);
        assert_eq!(
            check(Some("a\nb"), "a\nc\n"),
            Check::Differs { line: 2, want: "a\nb".into() },
            "the first differing line is named"
        );
        assert_eq!(check(Some("a"), "a\nextra\n"), Check::Differs { line: 2, want: "a".into() }, "extra output");
        assert_eq!(check(Some("a\nb"), ""), Check::Differs { line: 1, want: "a\nb".into() });
    }
}
