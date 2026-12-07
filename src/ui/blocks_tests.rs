use super::*;
use crate::markup::parse;
use ratatui::style::Modifier;

fn doc(text: &str, width: usize, mode: Mode) -> Doc {
    render(&parse(text), width, mode, &crate::markup::label_of, 0)
}

fn rows(d: &Doc) -> Vec<String> {
    d.rows.iter().map(|r| r.line.spans.iter().map(|s| s.content.as_ref()).collect()).collect()
}

fn has(line: &Line, m: Modifier) -> bool {
    line.spans.iter().any(|s| s.style.add_modifier.contains(m))
}

#[test]
fn headings_by_level_and_a_blank_line_before() {
    let d = doc("# 4 Kap\n\nText\n\n## 4.5 Abschnitt\n\n### Unter\n\nEnde", 40, Mode::Reader);
    let t = rows(&d);
    assert_eq!(t[0], "4 Kap");
    assert_eq!(t[1], "", "one blank row after a block");
    let h2 = t.iter().position(|l| l == "4.5 Abschnitt").unwrap();
    assert_eq!((t[h2 - 2].as_str(), t[h2 - 1].as_str()), ("", ""), "two blank rows before # and ##");
    let h3 = t.iter().position(|l| l == "Unter").unwrap();
    assert_eq!(t[h3 - 1], "");
    assert_ne!(t[h3 - 2], "", "one blank row before ###");
    for (i, accent) in [(0, true), (h2, true), (h3, false)] {
        let l = &d.rows[i].line;
        assert!(has(l, Modifier::BOLD), "row {i}");
        assert_eq!(l.spans[0].style.fg == Some(ACCENT), accent, "row {i}");
    }
}

#[test]
fn page_and_heading_follow_every_row() {
    let d = render(&parse("# 1 Eins\n\nA\n\n@page 7\n\nB\n\n## 1.1 Zwei\n\nC"), 40, Mode::Reader, &crate::markup::label_of, 3);
    let t = rows(&d);
    let at = |s: &str| t.iter().position(|l| l == s).unwrap();
    assert_eq!((d.rows[at("A")].page, d.rows[at("B")].page, d.rows[at("C")].page), (3, 7, 7));
    assert_eq!(d.rows[at("A")].head, Some(0));
    assert_eq!(d.rows[at("C")].head, Some(1));
    assert_eq!(d.heads.len(), 2);
    assert_eq!((d.heads[1].page, d.heads[1].row, d.heads[1].text()), (7, at("1.1 Zwei"), "1.1 Zwei".to_string()));
    assert!(d.rows.iter().all(|r| r.line.width() <= 40));
}

#[test]
fn bullets_have_no_blank_row_between_them() {
    let t = rows(&doc("# 1 A\n\n• eins\n• zwei\n• drei\n\nEnde", 40, Mode::Reader));
    assert_eq!(t, ["1 A", "", "• eins", "• zwei", "• drei", "", "Ende"]);
}

#[test]
fn code_has_a_dim_gutter_and_wraps_with_an_arrow_at_the_indent() {
    let d = doc("```c\nint x;\n    call(alpha, beta, gamma, delta);\n```", 24, Mode::Reader);
    let t = rows(&d);
    assert_eq!(t[0], "▎ 1 int x;");
    assert!(t[1].starts_with("▎ 2     call(alpha"), "{t:?}");
    assert!(t[2].starts_with("▎   ") && t[2].contains("    ↪ "), "arrow at the code's indentation: {t:?}");
    assert!(t.iter().all(|l| l.chars().count() <= 24), "{t:?}");
    let all = t[1..].join(" ");
    for word in ["beta,", "gamma,", "delta);"] {
        assert!(all.contains(word), "{word} lost: {t:?}");
    }
    assert!(d.rows[0].line.spans[1].style.add_modifier.contains(Modifier::DIM), "the gutter number is dim");
    assert!(d.rows[2].line.spans.iter().any(|s| s.content == "↪ " && s.style.add_modifier.contains(Modifier::DIM)));
    assert!(d.rows[0].line.spans[0].style.add_modifier.contains(Modifier::DIM), "the bar is dim");
}

#[test]
fn gutter_width_follows_the_line_count() {
    let body: String = (0..10).map(|i| format!("x{i};\n")).collect();
    let t = rows(&doc(&format!("```c\n{body}```"), 30, Mode::Reader));
    assert_eq!(t[0], "▎  1 x0;");
    assert_eq!(t[9], "▎ 10 x9;");
}

#[test]
fn a_terminal_box_styles_dollar_command_comment_and_copies_the_command_only() {
    let d = doc("```term\nuser@pc:~$ git clone x  # hole es\nfertig\n```", 60, Mode::Reader);
    let t = rows(&d);
    assert_eq!(t, ["▎ $ git clone x  # hole es", "▎ fertig"]);
    let cmd = &d.rows[0].line;
    assert!(cmd.spans[1].style.add_modifier.contains(Modifier::DIM), "the dollar is dim");
    assert!(cmd.spans[2].style.add_modifier.contains(Modifier::BOLD) && cmd.spans[2].content == "git clone x");
    assert!(cmd.spans[3].style.add_modifier.contains(Modifier::DIM), "comment dim");
    assert_eq!(d.rows[0].action, Some(Action::Copy("git clone x".into())));
    assert_eq!(d.rows[1].action, None, "output is not copyable");
}

#[test]
fn a_terminal_line_renders_as_dollar_command_two_spaces_comment() {
    let t = rows(&doc("```term
student@vm:~/Code/pp$ cd ~/Code/x  # wechseln
student@vm:~/Code/pp$ ls
```", 60, Mode::Reader));
    assert_eq!(t, ["▎ $ cd ~/Code/x  # wechseln", "▎ $ ls"]);
    assert!(t.iter().all(|l| !l.contains("student@vm")), "the course prompt is gone: {t:?}");
}

#[test]
fn every_wrapped_row_of_a_command_copies_it() {
    let d = doc("```term\nu@h:~$ echo aaaa bbbb cccc dddd eeee\n```", 16, Mode::Reader);
    assert!(d.rows.len() > 1);
    assert!(d.rows.iter().all(|r| r.action == Some(Action::Copy("echo aaaa bbbb cccc dddd eeee".into()))));
}

const TABLE: &str = "| Name | Wert |\n|---|---|\n| alpha | eins |\n| beta | zwei |";

#[test]
fn a_table_is_a_grid_when_it_fits_and_records_when_it_does_not() {
    let wide = doc(TABLE, 40, Mode::Reader);
    let t = rows(&wide);
    assert_eq!(t[0], "┌───────┬──────┐");
    assert_eq!(t[1], "│ Name  │ Wert │");
    assert_eq!(t[2], "├───────┼──────┤");
    assert_eq!(t[3], "│ alpha │ eins │");
    assert_eq!(t[5], "└───────┴──────┘");
    assert!(has(&wide.rows[1].line, Modifier::BOLD));

    let narrow = doc(TABLE, 12, Mode::Reader);
    let t = rows(&narrow);
    assert_eq!(t, ["Name: alpha", "Wert: eins", "", "Name: beta", "Wert: zwei"]);
    assert!(narrow.rows[0].line.spans[0].style.add_modifier.contains(Modifier::DIM), "header dim");
}

#[test]
fn records_wrap_with_a_hanging_indent_and_lose_no_cell() {
    let t = rows(&doc("| K | Beschreibung |\n|---|---|\n| a | eins zwei drei vier fünf |", 14, Mode::Reader));
    let text = t.join(" ");
    for w in ["eins", "zwei", "drei", "vier", "fünf"] {
        assert!(text.contains(w), "{w}: {t:?}");
    }
    assert!(t.iter().all(|l| l.chars().count() <= 14), "{t:?}");
    assert!(t.iter().skip(2).any(|l| l.starts_with("  ")), "hanging indent: {t:?}");
}

#[test]
fn an_example_is_a_rule_in_the_reader_and_nothing_in_the_task() {
    let text = "Davor\n\n@ex 04.05a_main\n\nDanach\n\n@fig f.png Ein Bild\n\nEnde\n@page 3";
    let r = doc(text, 30, Mode::Reader);
    let t = rows(&r);
    assert!(t.iter().any(|l| l.starts_with("── Beispiel 04.05 a) ──") && l.chars().count() == 30), "{t:?}");
    assert!(t.iter().any(|l| l.starts_with("Abbildung: Ein Bild")), "{t:?}");
    assert!(r.rows.iter().any(|r| r.action == Some(Action::Fig("f.png".into()))));

    let k = doc(text, 30, Mode::Task);
    assert_eq!(rows(&k), ["Davor", "", "Danach", "", "Ende"], "no Ex, no Fig, no stray blank rows");
    assert_eq!(k.figs.iter().map(|f| f.file.as_str()).collect::<Vec<_>>(), ["f.png"]);
}

fn with_sizer(text: &str, mode: Mode, size: Option<(u16, u16)>) -> Doc {
    let mut sizer = move |_: &str| size;
    render_figs(&parse(text), 40, mode, &crate::markup::label_of, 0, Some(&mut sizer))
}

#[test]
fn a_figure_reserves_its_rows_right_under_its_caption() {
    for mode in [Mode::Task, Mode::Reader] {
        let d = with_sizer("Davor

@fig f.png Ein Bild

Danach", mode, Some((12, 5)));
        let t = rows(&d);
        assert_eq!(t[..3], ["Davor", "", "Abbildung: Ein Bild · klicken öffnet"], "{mode:?} {t:?}");
        let f = &d.figs[0];
        assert_eq!((f.caption, f.image), (Some(2), Some((3, 12, 5))));
        assert!(t[3..8].iter().all(String::is_empty), "five reserved rows: {t:?}");
        assert_eq!(&t[8..], ["", "Danach"], "the next text follows the image: {t:?}");
        assert_eq!(d.rows[2].action, Some(Action::Fig("f.png".into())));
    }
}

#[test]
fn a_figure_that_is_not_drawn_keeps_its_caption_only() {
    let d = with_sizer("Davor

@fig f.png

Danach", Mode::Task, None);
    assert_eq!(rows(&d), ["Davor", "", "Abbildung · klicken öffnet", "", "Danach"]);
    assert_eq!((d.figs[0].caption, d.figs[0].image), (Some(2), None));
}

#[test]
fn old_plain_text_looks_as_it_always_did() {
    let t = rows(&doc("Text davor\n\n5.6 Funktion printf\n\na) Gib x aus\nzweite Zeile\n\n• Punkt eins ist lang genug zum Umbruch hier", 24, Mode::Task));
    assert_eq!(t[0], "Text davor");
    assert_eq!(t[2], "5.6 Funktion printf");
    assert!(t.iter().any(|l| l == "a) Gib x aus") && t.iter().any(|l| l == "zweite Zeile"), "lines of a group stay apart: {t:?}");
    assert!(t.iter().any(|l| l.starts_with("• Punkt")) && t.last().unwrap().starts_with("  "), "{t:?}");
    let d = doc("5.6 Funktion printf\n\nb) Etwas", 40, Mode::Task);
    assert!(has(&d.rows[0].line, Modifier::BOLD) && d.rows[0].line.spans[0].style.fg.is_none(), "bold, no accent");
    assert_eq!(d.rows[2].line.spans[0].content, "b) ");
    assert!(d.heads.is_empty(), "old text has no structured headings");
}

#[test]
fn nothing_is_wider_than_the_width() {
    let text = "# 1 Ein sehr langer Titel der umbrochen werden muss\n\nEin langer Absatz mit vielen Wörtern darin.\n\n```c\nint a_very_long_identifier_name = 12345678;\n```\n\n```term\nu@h:~$ ls -la --color=auto /very/long/path\n```";
    for w in [10, 16, 24, 40] {
        let d = doc(text, w, Mode::Reader);
        assert!(d.rows.iter().all(|r| r.line.width() <= w), "width {w}: {:?}", rows(&d));
    }
}

#[test]
fn a_table_too_wide_wraps_inside_its_columns_instead_of_repeating_the_header() {
    // User report at 04.06d: one record per row repeated "Spezifizierer: … Typ: …" and did not read as a table.
    let src = "| Spezifizierer | Typ | Darstellungsart |\n|---|---|---|\n| d oder i | int | Dezimalzahl mit Vorzeichen |\n| e oder E | double | Exponentialdarstellung, z.B. 1.4142136e+00 |\n| % |  | Prozentzeichen |";
    let t = rows(&doc(src, 60, Mode::Reader));
    assert!(t.iter().all(|l| l.chars().count() <= 60), "{t:#?}");
    assert_eq!(t.iter().filter(|l| l.contains("Spezifizierer")).count(), 1, "the header once: {t:#?}");
    assert!(t[1].starts_with("│ Spezifizierer │ Typ    │"), "{t:#?}");
    let e = t.iter().position(|l| l.starts_with("│ e oder E")).expect("row");
    assert!(t[e + 1].starts_with("│               │        │ "), "the long cell goes on in its column: {t:#?}");
    let text = t.join(" ");
    assert!(text.contains("1.4142136e+00") && text.contains("Prozentzeichen"), "{t:#?}");
    assert!(!t.iter().any(|l| l.starts_with("├") && t.iter().position(|x| x == l) > Some(3)), "no rules: the first cell tells rows apart\n{t:#?}");
}

#[test]
fn table_cells_take_the_inline_c_colours() {
    // User report: the printf table (S. 90) had no syntax colours, the prose around it had.
    let src = "| Spezifizierer | Typ | Darstellungsart |
|---|---|---|
| s | char * | Zeichenkette |
| u | unsigned int | ohne Vorzeichen |";
    let d = doc(src, 70, Mode::Reader);
    let coloured = |word: &str| d.rows.iter().flat_map(|r| r.line.spans.iter()).any(|s| s.content.trim() == word && s.style.fg.is_some());
    assert!(coloured("char") && coloured("unsigned") && coloured("int"), "types are coloured");
    assert!(!coloured("Zeichenkette"), "prose stays plain");
    let t = rows(&d);
    let w: Vec<usize> = t.iter().filter(|l| l.contains('│')).map(|l| l.chars().count()).collect();
    assert!(w.len() >= 3 && w.iter().all(|&x| x == w[0]), "the columns still line up
{}", t.join("
"));
}
