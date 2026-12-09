//! Start-up decisions that are not the terminal: which course folder, where the content is,
//! and the German words when something is wrong.

use crate::catalog::FsSource;
use crate::exec;
use std::path::{Path, PathBuf};

const USAGE: &str = "Aufruf: pp <Kursordner>";

/// The user's home folder as the shell would say it.
pub fn user_home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// A leading `~`, `~/` or `~\` is the home folder (cmd and PowerShell do not expand it, and a
/// path typed on the setup screen never saw a shell). Everything else is left as it is.
pub fn expand_tilde(text: &str, home: Option<&Path>) -> PathBuf {
    let rest = match text.strip_prefix('~') {
        Some("") => Some(""),
        Some(r) => r.strip_prefix(['/', '\\']),
        None => None,
    };
    match (rest, home) {
        (Some(rest), Some(h)) => if rest.is_empty() { h.to_path_buf() } else { h.join(rest) },
        _ => PathBuf::from(text),
    }
}

/// The course folder: the argument, else the current folder (or its parent, when he starts pp
/// inside an example), else the one from last time, else the default clone folder. Errors name
/// the path as he typed it.
pub fn find_root(arg: Option<&str>, cwd: &Path, last: Option<PathBuf>, default: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(given) = arg {
        let expanded = expand_tilde(given, user_home().as_deref());
        let path = expanded.as_path();
        if !path.is_dir() {
            return Err(format!("Ordner nicht gefunden: {given}"));
        }
        let full = std::fs::canonicalize(path).map_err(|_| format!("Ordner nicht gefunden: {given}"))?;
        let full = exec::plain(&full);
        return if FsSource::looks_like_course(&full) {
            Ok(full)
        } else {
            Err(format!("{given} enthält keine Beispiele (Ordner wie 04.05a_name mit .c-Dateien). {USAGE}"))
        };
    }
    let candidates = [Some(cwd.to_path_buf()), cwd.parent().map(Path::to_path_buf), last, default];
    candidates
        .into_iter()
        .flatten()
        .find(|p| FsSource::looks_like_course(p))
        .ok_or_else(|| format!("Kein Kursordner gefunden (Ordner wie 04.05a_name mit .c-Dateien). {USAGE}"))
}

/// Where the content files are looked up, first hit wins: `PP_CONTENT`, then `<home>/content`,
/// then the folder next to the source this binary was built from.
pub fn content_dirs(pp_content: Option<PathBuf>, home: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = pp_content.filter(|p| !p.as_os_str().is_empty()).into_iter().collect();
    dirs.push(home.join("content"));
    dirs.push(PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/content")));
    dirs
}

/// Greedy word wrap to `width` columns (never clips: a long word gets its own line).
pub fn wrap(text: &str, width: usize) -> String {
    let width = width.max(20);
    let mut out = String::new();
    let mut len = 0;
    for word in text.split_whitespace() {
        let w = word.chars().count();
        if len > 0 && len + 1 + w > width {
            out.push('\n');
            len = 0;
        } else if len > 0 {
            out.push(' ');
            len += 1;
        }
        out.push_str(word);
        len += w;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_leading_tilde_is_the_home_folder() {
        let h = Path::new("/home/k");
        assert_eq!(expand_tilde("~", Some(h)), h);
        assert_eq!(expand_tilde("~/pp/kurs", Some(h)), h.join("pp/kurs"));
        assert_eq!(expand_tilde("~\\pp", Some(h)), h.join("pp"));
        assert_eq!(expand_tilde("~other/x", Some(h)), PathBuf::from("~other/x"), "only the bare tilde");
        assert_eq!(expand_tilde("a/~/b", Some(h)), PathBuf::from("a/~/b"));
        assert_eq!(expand_tilde("~/x", None), PathBuf::from("~/x"));
    }

    #[test]
    fn a_missing_folder_is_named_as_given() {
        let e = find_root(Some("no/such\\dir"), Path::new("."), None, None).unwrap_err();
        assert_eq!(e, "Ordner nicht gefunden: no/such\\dir");
    }

    #[test]
    fn a_folder_without_examples_says_what_is_expected() {
        let d = tmp("empty");
        let given = d.to_string_lossy().into_owned();
        let e = find_root(Some(&given), Path::new("."), None, None).unwrap_err();
        assert!(e.starts_with(&format!("{given} enthält keine Beispiele (Ordner wie 04.05a_name mit .c-Dateien)")), "{e}");
        assert!(e.ends_with("Aufruf: pp <Kursordner>"));
    }

    #[test]
    fn a_course_folder_is_found_from_the_argument_or_the_cwd() {
        let d = tmp("course");
        std::fs::create_dir_all(d.join("04.05a_main")).unwrap();
        let by_arg = find_root(Some(&d.to_string_lossy()), Path::new("."), None, None).unwrap();
        assert!(by_arg.ends_with(d.file_name().unwrap()));
        let inside = d.join("04.05a_main");
        assert_eq!(find_root(None, &inside, None, None).unwrap(), d, "starting inside an example finds the course");
        assert!(find_root(None, &tmp("nothing"), None, None).unwrap_err().starts_with("Kein Kursordner gefunden"));
        assert_eq!(find_root(None, &tmp("nothing2"), Some(d.clone()), None).unwrap(), d, "last time");
    }

    #[test]
    fn the_default_clone_folder_is_the_last_candidate() {
        let d = tmp("default");
        std::fs::create_dir_all(d.join("04.05a_main")).unwrap();
        let found = find_root(None, &tmp("elsewhere"), None, Some(d.clone())).unwrap();
        assert_eq!(found, d, "a course in the default folder is used without asking");
        let last = tmp("last");
        std::fs::create_dir_all(last.join("04.05a_main")).unwrap();
        assert_eq!(find_root(None, &tmp("elsewhere2"), Some(last.clone()), Some(d)).unwrap(), last, "last time wins");
    }

    #[test]
    fn content_lookup_order() {
        let home = Path::new("/h");
        let dirs = content_dirs(Some(PathBuf::from("/mine")), home);
        assert_eq!(dirs[0], PathBuf::from("/mine"));
        assert_eq!(dirs[1], home.join("content"));
        assert!(dirs[2].ends_with("content") && dirs.len() == 3, "the baked path is last");
        assert_eq!(content_dirs(None, home).len(), 2);
        assert_eq!(content_dirs(Some(PathBuf::new()), home).len(), 2, "an empty variable is unset");
    }

    #[test]
    fn long_messages_wrap_without_clipping() {
        let text = "Ordner nicht gefunden: eine sehr lange Angabe die nicht in eine Zeile passt";
        let wrapped = wrap(text, 30);
        assert!(wrapped.lines().all(|l| l.chars().count() <= 30), "{wrapped}");
        assert_eq!(wrapped.split_whitespace().collect::<Vec<_>>().join(" "), text);
    }
}
