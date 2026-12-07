//! What an example asks him to do. Decided once from the task's last paragraph, the script's
//! output and the code; every flow (keys, checks, result rows, badge) asks this, never the
//! phrases again.

use crate::content::Content;
use crate::write_task;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    /// Code to run and look at; nothing to check against.
    Run,
    /// Guess the output, then run.
    Predict,
    /// Change the code in the editor; checked against the script's output (or the solution's).
    Write,
    /// Change the code so the program ends with each listed exit code once (04.05b: 0 and 1).
    /// Empty: only show the code (04.05c, "welchen Rückgabewert liefert …").
    ExitCode(Vec<i32>),
    /// Several programs chained with `&&` (04.05d): guess what the chain prints.
    Chain,
    /// The script shows a compiler error: the build must fail like that (05.04g).
    CompileError,
    /// Run and read off values for Moodle (05.04a): nothing to check here.
    Measure,
    /// A question with a written answer and no output (05.07b).
    Answer,
}

impl Kind {
    /// He works in the editor (each save runs), not in the prediction field.
    pub fn edits(&self) -> bool {
        matches!(self, Kind::Write | Kind::ExitCode(_) | Kind::Measure)
    }

    /// The badge in the task pane's corner.
    pub fn badge(&self) -> &'static str {
        match self {
            Kind::Run => "Ausprobieren",
            Kind::Predict | Kind::Chain => "Vorhersage",
            Kind::Write => "Schreiben",
            Kind::ExitCode(_) => "Exit-Code",
            Kind::CompileError => "Compiler",
            Kind::Measure => "Messen",
            Kind::Answer => "Antwort",
        }
    }
}

/// The kind of the example whose first file is `code`, with `files` files and its content.
pub fn kind(code: &str, files: usize, content: Option<&Content>) -> Kind {
    let task = content.map_or("", |c| c.task.as_str());
    let para = write_task::last_paragraph(task).to_lowercase();
    let expected: Vec<&str> = content.map(|c| c.expected.values().map(String::as_str).filter(|e| !e.trim().is_empty()).collect()).unwrap_or_default();
    if expected.iter().any(|e| is_compile_error(e)) {
        return Kind::CompileError;
    }
    // 04.08a also names Moodle, but checks against the script's output first.
    if para.contains("moodle") && expected.is_empty() {
        return Kind::Measure;
    }
    // The program's exit code, not a function's return value (06.01a "den Rückgabewert der
    // Variable d2 zuweist").
    if para.contains("rückgabewert") && para.contains("programm") && !para.contains("funktion") {
        return Kind::ExitCode(exit_codes(&para));
    }
    if files > 1 && (para.contains("nur aus, wenn") || para.contains("&&")) {
        return Kind::Chain;
    }
    if write_task::is_write_task(code, task) {
        return Kind::Write;
    }
    let answer = content.is_some_and(|c| !c.answer.trim().is_empty());
    if answer && expected.is_empty() {
        return Kind::Answer;
    }
    if expected.is_empty() { Kind::Run } else { Kind::Predict }
}

/// `p.c:5:2: error: …`: what clang prints for a build that fails.
pub fn is_compile_error(text: &str) -> bool {
    let first = text.lines().next().unwrap_or("").trim();
    let mut parts = first.splitn(4, ':');
    let (Some(file), Some(line), Some(col), Some(rest)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { return false };
    file.ends_with(".c") && line.trim().parse::<u32>().is_ok() && col.trim().parse::<u32>().is_ok() && rest.trim_start().starts_with("error")
}

/// The numbers right after each "Rückgabewert" ("mit dem Rückgabewert 0 und … 1"), in order,
/// without repeats.
fn exit_codes(para: &str) -> Vec<i32> {
    let mut codes = Vec::new();
    for (at, _) in para.match_indices("rückgabewert") {
        let rest = para[at + "rückgabewert".len()..].trim_start_matches(|c: char| c.is_alphabetic()).trim_start();
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
        if let Ok(n) = digits.parse::<i32>()
            && !codes.contains(&n)
        {
            codes.push(n);
        }
    }
    codes
}

/// What `./p1 && ./p2 && …` prints: each program's output in order, up to and including the
/// first one that ends with a code other than 0. `None` until every program needed has run.
pub fn chain_output<'a>(runs: impl IntoIterator<Item = Option<(&'a str, Option<i32>)>>) -> Option<String> {
    let mut out = String::new();
    for run in runs {
        let (stdout, code) = run?;
        out.push_str(stdout);
        if code != Some(0) {
            break;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    const CODE: &str = "#include <stdio.h>\n\nint main(void)\n{\n\tprintf(\"x\\n\");\n}";

    fn content(task: &str, expected: &str, answer: &str) -> Content {
        let mut e = BTreeMap::new();
        e.insert("p.c".to_string(), expected.to_string());
        Content { task: task.into(), expected: e, answer: answer.into(), ..Content::default() }
    }

    /// One row per special case found in the course (all chapters, 04.05 to 06.01): the task's
    /// last paragraph, the script's output and its answer, shortened to what decides.
    #[test]
    fn every_special_case_of_the_course_has_its_kind() {
        let rows: &[(&str, &str, &str, &str, usize, Kind)] = &[
            ("04.05a", "b) Erstellen Sie nun im Code-Editor eine main-Funktion.\n\n@page 83", "", "", 1, Kind::Write),
            ("04.05b", "a) Beenden Sie das nachfolgende Programm einmal mit dem Rückgabewert 0 und einmal mit dem Rückgabewert 1. Führen Sie das Programm in der Shell aus und lassen Sie sich den Rückgabewert anzeigen.", "0", "", 1, Kind::ExitCode(vec![0, 1])),
            ("04.05c", "b) Überprüfen Sie, welchen Rückgabewert ein Programm liefert, wenn Sie die Anweisung return weglassen.", "", "", 1, Kind::ExitCode(vec![])),
            ("04.05d", "c) Übersetzen Sie alle Programme. Führen Sie anschließend Programm i + 1 nur aus, wenn Programm i fehlerfrei ausgeführt wurde.", "p1", "", 6, Kind::Chain),
            ("04.06i", "Damit das funktioniert, werden Argumente erweitert.\n\n@page 95", "a: 127\nb: 4294967295", "", 1, Kind::Predict),
            ("04.06l", "a) Geben Sie in Zeile 8 die korrekte Längenangabe an.", "ff", "", 1, Kind::Write),
            ("04.06m", "b) Geben Sie die Datenwortbreite sowie den Wert der Variable a wie nachfolgend angegeben aus.", "Länge in Byte: 2", "", 1, Kind::Write),
            ("04.06q", "a) Geben Sie die Zahl 123 dezimal mit Mindestbreite 1, 3 und 6 aus.\n\n@page 101", "123", "", 1, Kind::Write),
            ("04.06t", "b) Geben Sie die Zahl 12 dezimal zweifach aus. Was fällt Ihnen auf?", "+0000012", "Bei der Ausgabe …", 1, Kind::Write),
            ("04.08a", "a) Kommentieren Sie dann die Zeilen 5 - 8 sowie 13 - 15 aus.", "Zeile  9", "", 1, Kind::Write),
            ("06.01a", "a) Erweitern Sie den Code um die Funktion times2 und weisen Sie den Rückgabewert der Variable d2 zu.", "", "", 1, Kind::Write),
            ("04.08a-moodle", "a) Kommentieren Sie die Zeilen aus. Wenn Ihr Programm die korrekte Ausgabe liefert, markieren Sie die Aufgabe in Moodle.", "Zeile  9", "", 1, Kind::Write),
            ("05.04a", "a) Bestimmen Sie die Datenwortgrößen, indem Sie die Datei p.c entsprechend ändern. Tragen Sie Ihre Ergebnisse in Moodle ein.", "", "", 1, Kind::Measure),
            ("05.04g", "a) Versuchen Sie, den C-Code zu übersetzen.", "p.c:5:2: error: use of undeclared identifier 'bool'\n1 error generated.", "", 1, Kind::CompileError),
            ("05.04h", "Nachfolgendes Codebeispiel definiert ein 4 Bit breites Datenwort.", "", "", 1, Kind::Run),
            ("05.04o", "a) Übersetzen Sie den nachfolgenden Code und führen Sie ihn aus.", "Passt nicht", "", 1, Kind::Predict),
            ("05.06i", "e) Leiten Sie aus den Beispielen Typ und Konstanten-Makro ab. Geben Sie dann den Code an, mit dem Sie eine Variable a deklarieren.", "", "", 1, Kind::Write),
            ("05.07b", "b) Wieviele implizite Typumwandlung finden hier statt? Welche?", "", "Es finden vier statt.", 1, Kind::Answer),
            ("05.07e", "a) Verändern Sie den Code so, dass Sie a und b umwandeln. Warum ist das Ergebnis abgeschnitten?", "c: 0x5679", "Die Berechnung …", 1, Kind::Write),
        ];
        for (id, task, expected, answer, files, want) in rows {
            let c = content(task, expected, answer);
            assert_eq!(kind(CODE, *files, Some(&c)), *want, "{id}");
        }
    }

    #[test]
    fn without_content_the_code_decides() {
        assert_eq!(kind(CODE, 1, None), Kind::Run);
        assert_eq!(kind("int main(void)\n{\n\tprintf(\"%d\", x); // soll: 3\n}", 1, None), Kind::Write);
    }

    #[test]
    fn compile_errors_are_recognised_by_their_first_line() {
        assert!(is_compile_error("p.c:5:2: error: GNU decimal type extension not supported"));
        assert!(!is_compile_error("p.c:5:2: warning: unused"));
        assert!(!is_compile_error("Ergebnis: 3"));
    }

    #[test]
    fn the_chain_stops_after_the_first_failing_program() {
        let runs = [("p1\n", 0), ("p2\n", 0), ("p3\n", 0), ("p4\n", 1), ("p5\n", 0), ("p6\n", 0)];
        let out = chain_output(runs.iter().map(|(s, c)| Some((*s, Some(*c)))));
        assert_eq!(out.as_deref(), Some("p1\np2\np3\np4\n"));
        // A program the chain needs has not run yet: no output to compare.
        assert_eq!(chain_output([Some(("p1\n", Some(0))), None]), None);
        // After a failure the rest is never needed.
        assert_eq!(chain_output([Some(("p1\n", Some(1))), None]).as_deref(), Some("p1\n"));
    }

    #[test]
    fn only_editing_kinds_edit() {
        assert!(Kind::Write.edits() && Kind::ExitCode(vec![0]).edits() && Kind::Measure.edits());
        assert!(!Kind::Predict.edits() && !Kind::Chain.edits() && !Kind::Answer.edits() && !Kind::Run.edits());
    }

    /// Prints every example of the real course with its kind (`cargo test scan_course_kinds
    /// -- --ignored --nocapture`). Reads the course and the content folder, writes nothing.
    #[test]
    #[ignore]
    fn scan_course_kinds() {
        use crate::catalog::{FsSource, Source, scan};
        use crate::content::{ContentSource, FsContent};
        let src = FsSource::new(r"F:\Coding\Programmierpraktikum");
        let content = FsContent { dirs: vec![std::path::PathBuf::from(r"F:\Coding\pp-trainer\content")] };
        for e in &scan(&src).unwrap() {
            let code = e.files.first().and_then(|f| src.read(&e.name, f).ok()).unwrap_or_default();
            let c = content.get(&e.name);
            println!("{:<36} {:?}", e.name, kind(&code, e.files.len(), c.as_ref()));
        }
    }
}
