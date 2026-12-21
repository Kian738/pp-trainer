//! The folder copy behind "Zahl ziehen": the example runs with changed code in a copy of its
//! folder, so the course repository is never written and headers next to the file still work.

use crate::app::Job;
use std::io;
use std::path::{Path, PathBuf};

/// Where this process puts its copies: `<temp>/pp-variant/<pid>`, so two windows of pp never
/// clean up each other's copy.
pub fn root() -> PathBuf {
    std::env::temp_dir().join("pp-variant").join(std::process::id().to_string())
}

/// Removes the copies under `base` older than `age` (left behind by a window that was closed
/// hard). Called at start; errors are ignored, a leftover only costs disk space.
pub fn sweep(base: &Path, age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e >= age);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Copies the files of the job's folder (not subfolders) to `<base>/<example>`, writes `code`
/// into the copy of the job's file and returns the job pointing at it.
pub fn prepare(job: &Job, code: &str, base: &Path) -> io::Result<Job> {
    let name = Path::new(&job.example).file_name().ok_or_else(|| io::Error::other("no example name"))?;
    let dest = base.join(name);
    std::fs::create_dir_all(&dest)?;
    if let Some(dir) = job.path.parent() {
        for entry in std::fs::read_dir(dir)?.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                // A sibling that cannot be copied is not worth failing the run for.
                let _ = std::fs::copy(entry.path(), dest.join(entry.file_name()));
            }
        }
    }
    let file = job.path.file_name().ok_or_else(|| io::Error::other("no file name"))?;
    let path = dest.join(file);
    std::fs::write(&path, code)?;
    Ok(Job { path, ..job.clone() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_removes_old_copies_and_keeps_fresh_ones() {
        let tmp = std::env::temp_dir().join(format!("pp-variant-sweep-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("1")).unwrap();
        sweep(&tmp, std::time::Duration::from_secs(3600));
        assert!(tmp.join("1").exists(), "a fresh copy (another window) stays");
        sweep(&tmp, std::time::Duration::ZERO);
        assert!(!tmp.join("1").exists());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn the_copy_has_the_changed_file_and_its_siblings_and_the_original_stays() {
        let tmp = std::env::temp_dir().join(format!("pp-variant-test-{}", std::process::id()));
        let src = tmp.join("course").join("04.06i_x");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("p.c"), "int a = 5;").unwrap();
        std::fs::write(src.join("h.h"), "#define X 1").unwrap();
        let job = Job { id: 3, example: "04.06i_x".into(), file: "p.c".into(), path: src.join("p.c"), stdin: None, args: vec![] };
        let out = prepare(&job, "int a = 7;", &tmp.join("copies")).unwrap();
        assert_eq!(std::fs::read_to_string(&out.path).unwrap(), "int a = 7;");
        assert_eq!(std::fs::read_to_string(out.path.with_file_name("h.h")).unwrap(), "#define X 1");
        assert!(!out.path.with_file_name("sub").exists(), "files only");
        assert_eq!(std::fs::read_to_string(src.join("p.c")).unwrap(), "int a = 5;", "the original is untouched");
        assert_eq!((out.id, out.file.as_str()), (3, "p.c"));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
