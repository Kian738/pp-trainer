//! The words of the result pane, in one place: one word per thing. The rows above the output
//! say what was checked (`Vorhersage`, `Ausgabe`, `Code`); each source of a reference has one
//! name (`im Skript`, `Musterlösung`).

/// Row labels, padded to one width so the glyphs line up.
pub const ROW_PREDICTION: &str = "Vorhersage";
pub const ROW_OUTPUT: &str = "Ausgabe";
pub const ROW_CODE: &str = "Code";
pub const ROW_WIDTH: usize = 12;

/// Where a reference comes from.
pub const SCRIPT: &str = "im Skript";
pub const SOLUTION: &str = "Musterlösung";

pub const MATCHES: &str = "stimmt";
pub const SAME_AS_SCRIPT: &str = "wie im Skript";
pub const SAME_AS_SOLUTION: &str = "wie Musterlösung";
/// The question above the input field of a program that reads input.
pub const STDIN_LABEL: &str = "Eingabe für das Programm";
/// Shown instead of a verdict when the program printed a value it never set.
pub const RANDOM_VALUE: &str = "Wert zufällig (nicht initialisiert)";
pub const OTHER_THAN_SCRIPT: &str = "anders als im Skript";
pub const CODE_DIFFERS: &str = "weicht ab";
pub const CODE_DIFFERS_OUTPUT_OK: &str = "weicht ab, Ausgabe stimmt";
pub const SOLUTION_RUNNING: &str = "Musterlösung läuft …";

/// Section titles below the rows.
pub const OUTPUT: &str = "Ausgabe";
pub const YOUR_PREDICTION: &str = "Deine Vorhersage";
pub const OUTPUT_IN_SCRIPT: &str = "Ausgabe im Skript";
pub const OUTPUT_OF_SOLUTION: &str = "Ausgabe der Musterlösung";
pub const CODE_OF_SOLUTION: &str = "Code der Musterlösung";
pub const COMPILER: &str = "Compiler";

/// `1 Warnung`, `2 Warnungen`.
pub fn warnings(n: usize) -> String {
    if n == 1 { "1 Warnung".into() } else { format!("{n} Warnungen") }
}
