use super::*;
use std::fs;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pp-start-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn course_dir(name: &str) -> PathBuf {
    let d = tmp(name);
    fs::create_dir_all(d.join("04.05a_hallo")).unwrap();
    d
}

fn pdf_dir(name: &str) -> PathBuf {
    let d = tmp(name);
    fs::create_dir_all(d.join("Kapitel")).unwrap();
    fs::write(d.join("a.pdf"), b"").unwrap();
    fs::write(d.join("Kapitel").join("b.PDF"), b"").unwrap();
    d
}

/// Types `text` as one burst (a drop), starting at `t0`.
fn burst(st: &mut Start, text: &str, t0: Instant) -> Instant {
    let mut t = t0;
    for c in text.chars() {
        st.on_key(Key::Char(c), t);
        t += Duration::from_millis(2);
    }
    t
}

#[test]
fn path_of_strips_quotes_and_the_powershell_call_operator() {
    assert_eq!(path_of("  \"C:\\Mit Leer\\PP\"  "), PathBuf::from("C:\\Mit Leer\\PP"));
    assert_eq!(path_of("& 'C:\\x'"), PathBuf::from("C:\\x"));
    assert_eq!(path_of("/home/k/pp"), PathBuf::from("/home/k/pp"));
}

#[test]
fn classify_tells_course_pdfs_other_and_missing_apart() {
    assert_eq!(classify(&course_dir("cls-course")), Kind::Course);
    assert_eq!(classify(&pdf_dir("cls-pdf")), Kind::Pdfs(2));
    assert_eq!(classify(&tmp("cls-other")), Kind::Other);
    assert_eq!(classify(Path::new("Z:/gibt/es/nicht/pp")), Kind::NoDir);
    assert_eq!(classify(Path::new("")), Kind::NoDir);
}

#[test]
fn a_dropped_course_folder_is_taken_after_the_burst_settles() {
    let dir = course_dir("drop-course");
    let mut st = Start::new(PathBuf::from("/default"), None, Script::Present);
    let t = burst(&mut st, &dir.display().to_string(), Instant::now());
    assert_eq!(st.tick(t + Duration::from_millis(10)), Step::Stay, "not yet quiet");
    assert_eq!(st.tick(t + SETTLE), Step::Open(dir));
}

#[test]
fn a_typed_path_waits_for_enter() {
    let dir = course_dir("typed");
    let mut st = Start::new(PathBuf::from("/default"), None, Script::Present);
    let mut t = Instant::now();
    for c in dir.display().to_string().chars() {
        st.on_key(Key::Char(c), t);
        t += Duration::from_millis(120);
    }
    assert_eq!(st.tick(t + Duration::from_secs(2)), Step::Stay);
    assert_eq!(st.on_key(Key::Enter, t), Step::Open(dir));
}

#[test]
fn dropped_pdfs_start_the_import_and_its_end_opens_the_trainer() {
    let pdfs = pdf_dir("drop-pdf");
    let course = course_dir("drop-pdf-course");
    let mut st = Start::new(PathBuf::from("/default"), Some(course.clone()), Script::Missing);
    assert_eq!(st.dropped(&pdfs.display().to_string()), Step::Import(pdfs.clone()));
    assert_eq!(st.script, Script::Importing);
    assert_eq!(st.dropped(&pdfs.display().to_string()), Step::Stay, "one import at a time");
    assert_eq!(st.on_key(Key::Quit, Instant::now()), Step::Stay, "Ctrl+C waits for the import");
    assert_eq!(st.imported(Ok("Skript: 12 Kapitel".into())), Some(course));
}

#[test]
fn pdfs_without_an_importer_say_why() {
    let pdfs = pdf_dir("noimp");
    let mut st = Start::new(PathBuf::from("/default"), None, Script::NoImporter);
    assert_eq!(st.dropped(&pdfs.display().to_string()), Step::Stay);
    assert!(st.note.as_deref().unwrap().contains("PDF-Import fehlt"));
}

#[test]
fn enter_clones_and_a_failed_clone_can_be_retried() {
    let mut st = Start::new(tmp("clone-target"), None, Script::Missing);
    assert_eq!(st.on_key(Key::Enter, Instant::now()), Step::Clone);
    assert_eq!(st.course, Course::Cloning);
    assert_eq!(st.on_key(Key::Quit, Instant::now()), Step::Stay);
    assert_eq!(st.cloned(Err("kein Netz".into())), None);
    assert_eq!(st.course, Course::Failed("kein Netz".into()));
    assert_eq!(st.on_key(Key::Enter, Instant::now()), Step::Clone);
    assert_eq!(st.cloned(Ok(())), None, "empty clone is no course");
    assert!(matches!(st.course, Course::Failed(_)));
}

#[test]
fn a_cloned_course_opens_once_the_script_is_settled() {
    let dir = course_dir("clone-ok");
    let mut st = Start::new(dir.clone(), None, Script::Missing);
    st.on_key(Key::Enter, Instant::now());
    assert_eq!(st.cloned(Ok(())), None, "script still missing: he may still drop the PDFs");
    assert_eq!(st.on_key(Key::Enter, Instant::now()), Step::Open(dir.clone()), "Enter skips the script");
    let mut st = Start::new(dir.clone(), None, Script::Present);
    st.on_key(Key::Enter, Instant::now());
    assert_eq!(st.cloned(Ok(())), Some(dir));
}

#[test]
fn esc_and_ctrl_backspace_clear_the_path_and_quit_works_when_idle() {
    let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
    burst(&mut st, "abc", Instant::now());
    st.on_key(Key::Menu, Instant::now());
    assert!(st.typed.is_empty());
    burst(&mut st, "abc", Instant::now());
    st.on_key(Key::DeleteWord, Instant::now());
    assert!(st.typed.is_empty());
    assert_eq!(st.on_key(Key::Quit, Instant::now()), Step::Quit);
}

#[test]
fn a_folder_that_is_neither_gets_a_note() {
    let other = tmp("neither");
    let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
    assert_eq!(st.dropped(&other.display().to_string()), Step::Stay);
    assert!(st.note.as_deref().unwrap().starts_with("Weder"));
}

/// User report (macOS): typing "/" took the root folder as a drop after a moment, so a path had
/// to start with a blank. A burst shorter than a path is typing; it waits for Enter.
#[test]
fn a_typed_slash_is_not_a_dropped_root_folder() {
    let mut st = Start::new(PathBuf::from("/d"), None, Script::Missing);
    let t = Instant::now();
    assert_eq!(st.on_key(Key::Char('/'), t), Step::Stay);
    assert_eq!(st.tick(t + Duration::from_secs(1)), Step::Stay);
    assert_eq!(st.typed, "/");
    assert_eq!(st.note, None);
}
