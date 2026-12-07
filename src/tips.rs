//! The Tipp of a write task, in stages: what could help, one more piece per request. The task
//! text starts alone; each stage that exists for the example is revealed on demand.

use crate::write_task;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Stage {
    /// The output the program must print. Only when it is not already in his code as `// soll:`.
    Output(String),
    /// The script's explanation (markup, as in `Content.explain`).
    Script(String),
    /// The official answer (markup, as in `Content.answer`). Only after his own attempt.
    Answer(String),
}

impl Stage {
    /// The line above the stage's content. The script's explanation has none: every Tipp comes
    /// from the script, so saying so is noise.
    pub fn title(&self) -> Option<&'static str> {
        match self {
            Stage::Output(_) => Some("So soll die Ausgabe aussehen:"),
            Stage::Script(_) => None,
            Stage::Answer(_) => Some("Lösung:"),
        }
    }
}

/// The stages that exist for an example, in the order they are shown. `expected` is the
/// script's output for the file, `explain` its explanation.
pub fn stages(code: &str, expected: Option<&str>, explain: &str) -> Vec<Stage> {
    let mut v = Vec::new();
    if write_task::soll_texts(code).is_empty()
        && let Some(reference) = write_task::reference(code, expected)
    {
        v.push(Stage::Output(reference));
    }
    if !explain.trim().is_empty() {
        v.push(Stage::Script(explain.trim_end().to_string()));
    }
    v
}

/// The dim row that reveals the next stage: `Tipp 1 von 2 ›`. `None` once all are shown (or
/// when there are none).
pub fn row_text(shown: usize, total: usize) -> Option<String> {
    (shown < total).then(|| format!("Tipp {} von {total} ›", shown + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOLL: &str = "int main()\n{\n\tputs(\"a\"); // soll: a\n}";
    const GAP: &str = "int main()\n{\n\t// TODO\n}";

    #[test]
    fn a_soll_comment_is_already_in_the_code_so_it_is_no_stage() {
        assert_eq!(stages(SOLL, Some("a"), ""), []);
        assert_eq!(stages(SOLL, None, "Erklärung"), [Stage::Script("Erklärung".into())]);
    }

    #[test]
    fn the_scripts_output_is_stage_one_and_the_explanation_stage_two() {
        assert_eq!(stages(GAP, Some("x: 1"), "Erklärung\n"), [Stage::Output("x: 1".into()), Stage::Script("Erklärung".into())]);
        assert_eq!(stages(GAP, Some("x: 1"), "  \n"), [Stage::Output("x: 1".into())]);
    }

    #[test]
    fn nothing_known_means_no_stage() {
        assert_eq!(stages(GAP, None, ""), []);
        assert_eq!(stages(GAP, Some("  "), ""), []);
    }

    #[test]
    fn the_row_counts_only_what_exists_and_goes_when_all_are_shown() {
        assert_eq!(row_text(0, 2).as_deref(), Some("Tipp 1 von 2 ›"));
        assert_eq!(row_text(1, 2).as_deref(), Some("Tipp 2 von 2 ›"));
        assert_eq!(row_text(2, 2), None);
        assert_eq!(row_text(0, 1).as_deref(), Some("Tipp 1 von 1 ›"));
        assert_eq!(row_text(0, 0), None);
    }
}
