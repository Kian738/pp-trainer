//! The script import: `pp-import`, shipped next to `pp`, reads the PP script PDFs (Angabe and
//! Lösung) from Downloads and writes the content folder (see `tools/pp_import.py`). pp only finds
//! it, starts it in the background and shows its last line.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the app knows about the import.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Import {
    /// `pp-import` was found: the menu offers it.
    pub available: bool,
    /// A run is going (it takes about two minutes).
    pub running: bool,
    /// The last run's answer, shown in the header for the visit it arrived in.
    pub answer: Option<Result<String, String>>,
}

/// The importer's file name on this platform.
pub fn exe_name() -> &'static str {
    if cfg!(windows) { "pp-import.exe" } else { "pp-import" }
}

/// `pp-import` next to the running `pp`, else the first one on `PATH`.
pub fn find(pp_exe: Option<&Path>, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let beside = pp_exe.and_then(Path::parent).map(Path::to_path_buf);
    let on_path = path_var.map(|p| std::env::split_paths(p).collect::<Vec<_>>()).unwrap_or_default();
    beside.into_iter().chain(on_path).map(|d| d.join(exe_name())).find(|p| p.is_file())
}

/// Where the import writes: the first content folder pp reads (`PP_CONTENT`, else `<home>/content`).
pub fn target(content_dirs: &[PathBuf]) -> Option<PathBuf> {
    content_dirs.first().cloned()
}

/// The last non-empty line of a stream, trimmed.
fn last_line(bytes: &[u8]) -> Option<String> {
    String::from_utf8_lossy(bytes).lines().map(str::trim).rfind(|l| !l.is_empty()).map(str::to_string)
}

/// Runs the importer and waits. `pdfs`: the folder with the script PDFs; without it the importer
/// looks in Downloads, Desktop, Documents and their direct subfolders. Its own words come back: the last line it printed (stdout, else
/// stderr); success is its exit code 0. Nothing reaches the terminal pp draws on.
pub fn run(exe: &Path, out: &Path, pdfs: Option<&Path>) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.arg("--out").arg(out);
    if let Some(dir) = pdfs {
        cmd.arg("--pdfs").arg(dir);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let o = cmd.output().map_err(|e| format!("Import nicht gestartet: {e}"))?;
    let said = last_line(&o.stdout).or_else(|| last_line(&o.stderr));
    if o.status.success() {
        Ok(said.unwrap_or_else(|| "Skript importiert.".into()))
    } else {
        Err(said.unwrap_or_else(|| format!("Import fehlgeschlagen ({})", o.status)))
    }
}

/// Starts [`run`] on a thread; the answer goes to `tx`.
pub fn spawn(exe: PathBuf, out: PathBuf, pdfs: Option<PathBuf>, tx: std::sync::mpsc::Sender<crate::course::RepoMsg>) {
    std::thread::spawn(move || {
        let _ = tx.send(crate::course::RepoMsg::Imported(run(&exe, &out, pdfs.as_deref())));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-import-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_importer_next_to_pp_wins_over_path() {
        let (beside, other) = (tmp("beside"), tmp("other"));
        std::fs::write(beside.join(exe_name()), "").unwrap();
        std::fs::write(other.join(exe_name()), "").unwrap();
        let path = std::env::join_paths([&other]).unwrap();
        assert_eq!(find(Some(&beside.join("pp.exe")), Some(&path)), Some(beside.join(exe_name())));
        assert_eq!(find(Some(&tmp("empty").join("pp.exe")), Some(&path)), Some(other.join(exe_name())));
        assert_eq!(find(Some(&tmp("none").join("pp.exe")), None), None, "no importer: no menu row");
    }

    #[test]
    fn the_last_line_is_the_answer() {
        assert_eq!(last_line(b"a\nSkript importiert: 87 Aufgaben.\r\n\n"), Some("Skript importiert: 87 Aufgaben.".into()));
        assert_eq!(last_line("  \n".as_bytes()), None);
        assert_eq!(last_line("Lösung\n".as_bytes()), Some("Lösung".into()), "utf-8 stays");
    }

    #[test]
    fn the_target_is_the_first_content_folder() {
        assert_eq!(target(&[PathBuf::from("/a"), PathBuf::from("/b")]), Some(PathBuf::from("/a")));
        assert_eq!(target(&[]), None);
    }

    #[test]
    fn a_missing_importer_is_an_answer_not_a_panic() {
        let e = run(&tmp("gone").join(exe_name()), &tmp("out"), None).unwrap_err();
        assert!(e.starts_with("Import nicht gestartet"), "{e}");
    }
}
