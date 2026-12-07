//! The content bundle: a `content.zip` next to pp (or in the folder pp starts in) is unpacked
//! into the content folder at start, so a new machine needs no import and no copying by hand.
//!
//! - Any zip works: files at the top or inside one folder (`content/…`), `/` or `\` separators
//!   (Windows' "Komprimieren" and `Compress-Archive` write either). Only the file names count,
//!   because the content folder is flat; folders, dot files and unknown types are skipped, so a
//!   zip can never write outside the content folder.
//! - Unpacked once per zip: a stamp (size and modification time) in the content folder says which
//!   zip was taken. A newer zip next to pp replaces the files it contains, nothing else.
//! - Each file is written to a temporary name and renamed, so a broken zip leaves no half file.

use std::fs;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The one name pp looks for.
pub const NAME: &str = "content.zip";
/// The stamp of the last zip taken, inside the content folder.
const STAMP: &str = ".bundle";
/// File types the content folder holds: task texts, the script, figures.
const KINDS: &[&str] = &["json", "md", "png", "jpg", "jpeg", "gif"];

/// What unpacking did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// This zip was taken before.
    Same,
    /// Files written; `tasks` of them are task texts (`.json`).
    Installed { files: usize, tasks: usize },
}

/// The first `content.zip` next to the program, then in the start folder.
pub fn find(exe: Option<&Path>, cwd: &Path) -> Option<PathBuf> {
    let next_to_exe = exe.and_then(Path::parent).map(|d| d.join(NAME));
    next_to_exe.into_iter().chain([cwd.join(NAME)]).find(|p| p.is_file())
}

/// Unpacks `zip` into `dest` unless this very zip was taken already.
pub fn install(zip: &Path, dest: &Path) -> Result<Outcome, String> {
    let stamp = stamp_of(zip)?;
    if fs::read_to_string(dest.join(STAMP)).is_ok_and(|s| s.trim() == stamp) {
        return Ok(Outcome::Same);
    }
    let file = fs::File::open(zip).map_err(|e| format!("{NAME}: {e}"))?;
    let outcome = unpack(file, dest)?;
    fs::write(dest.join(STAMP), stamp).map_err(|e| format!("{}: {e}", dest.display()))?;
    Ok(outcome)
}

/// Size and modification time: a zip copied over with new content differs in one of them.
fn stamp_of(zip: &Path) -> Result<String, String> {
    let meta = fs::metadata(zip).map_err(|e| format!("{NAME}: {e}"))?;
    let secs = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    Ok(format!("{} {secs}", meta.len()))
}

/// Writes every content file of the archive into `dest`, flat.
pub fn unpack(reader: impl Read + Seek, dest: &Path) -> Result<Outcome, String> {
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("{NAME} ist kein lesbares Zip: {e}"))?;
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    let (mut files, mut tasks) = (0, 0);
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("{NAME}: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let raw = entry.name().map_err(|e| format!("{NAME}: {e}"))?.into_owned();
        let Some(name) = file_name(&raw) else { continue };
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).map_err(|e| format!("{NAME}: {name}: {e}"))?;
        let tmp = dest.join(format!(".{name}.part"));
        fs::write(&tmp, &bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
        fs::rename(&tmp, dest.join(&name)).map_err(|e| format!("{name}: {e}"))?;
        files += 1;
        tasks += usize::from(name.ends_with(".json"));
    }
    if files == 0 {
        return Err(format!("{NAME} enthält keine Aufgabentexte"));
    }
    Ok(Outcome::Installed { files, tasks })
}

/// The bare file name of an entry, if it is content: no folders, no dot files (`.DS_Store`,
/// macOS `__MACOSX/._x`), only known types.
fn file_name(entry: &str) -> Option<String> {
    if entry.split(['/', '\\']).any(|part| part == "__MACOSX") {
        return None;
    }
    let name = entry.rsplit(['/', '\\']).next()?;
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    (!name.starts_with('.') && KINDS.contains(&ext.as_str())).then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    fn zip_of(entries: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default();
        for (name, body) in entries {
            if name.ends_with('/') {
                w.add_directory(*name, opts).unwrap();
            } else {
                w.start_file(*name, opts).unwrap();
                w.write_all(body.as_bytes()).unwrap();
            }
        }
        let mut c = w.finish().unwrap();
        c.set_position(0);
        c
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-bundle-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn names_are_flat_and_only_content() {
        assert_eq!(file_name("content/04.05a_main.json").as_deref(), Some("04.05a_main.json"));
        assert_eq!(file_name("content\\04.05a_main-1.png").as_deref(), Some("04.05a_main-1.png"), "Compress-Archive on PowerShell 5");
        assert_eq!(file_name("skript.md").as_deref(), Some("skript.md"));
        assert_eq!(file_name("../../etc/evil.json").as_deref(), Some("evil.json"), "never outside the folder");
        assert_eq!(file_name("C:\\Windows\\x.json").as_deref(), Some("x.json"));
        assert_eq!(file_name("__MACOSX/content/._a.json"), None);
        assert_eq!(file_name("content/.DS_Store"), None);
        assert_eq!(file_name("content/run.exe"), None);
        assert_eq!(file_name("content/README"), None);
    }

    #[test]
    fn unpacks_a_zip_with_a_folder_flat() {
        let d = tmp("folder");
        let z = zip_of(&[("content/", ""), ("content/04.05a_main.json", "{}"), ("content/04.05a_main-1.png", "png"), ("content/notes.txt", "x")]);
        assert_eq!(unpack(z, &d), Ok(Outcome::Installed { files: 2, tasks: 1 }));
        assert_eq!(fs::read_to_string(d.join("04.05a_main.json")).unwrap(), "{}");
        assert!(d.join("04.05a_main-1.png").is_file());
        assert!(!d.join("content").exists() && !d.join("notes.txt").exists());
        assert!(fs::read_dir(&d).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".part")));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn replaces_only_the_files_in_the_zip() {
        let d = tmp("replace");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("a.json"), "old").unwrap();
        fs::write(d.join("mine.json"), "kept").unwrap();
        unpack(zip_of(&[("a.json", "new")]), &d).unwrap();
        assert_eq!(fs::read_to_string(d.join("a.json")).unwrap(), "new");
        assert_eq!(fs::read_to_string(d.join("mine.json")).unwrap(), "kept");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn refuses_a_zip_without_content_and_garbage() {
        let d = tmp("empty");
        assert!(unpack(zip_of(&[("x.txt", "")]), &d).unwrap_err().contains("keine Aufgabentexte"));
        assert!(unpack(Cursor::new(b"not a zip".to_vec()), &d).unwrap_err().contains("kein lesbares Zip"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn takes_a_zip_once_then_again_when_it_changes() {
        let (src, d) = (tmp("once-src"), tmp("once-dest"));
        fs::create_dir_all(&src).unwrap();
        let zip = src.join(NAME);
        fs::write(&zip, zip_of(&[("a.json", "1")]).into_inner()).unwrap();
        assert_eq!(install(&zip, &d), Ok(Outcome::Installed { files: 1, tasks: 1 }));
        assert_eq!(install(&zip, &d), Ok(Outcome::Same));
        fs::write(&zip, zip_of(&[("a.json", "22"), ("b.json", "3")]).into_inner()).unwrap();
        assert_eq!(install(&zip, &d), Ok(Outcome::Installed { files: 2, tasks: 2 }), "a new zip (other size) is taken");
        assert_eq!(fs::read_to_string(d.join("a.json")).unwrap(), "22");
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn finds_the_zip_next_to_pp_first() {
        let (exe_dir, cwd) = (tmp("find-exe"), tmp("find-cwd"));
        fs::create_dir_all(&exe_dir).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        let exe = exe_dir.join("pp");
        assert_eq!(find(Some(&exe), &cwd), None);
        fs::write(cwd.join(NAME), "z").unwrap();
        assert_eq!(find(Some(&exe), &cwd), Some(cwd.join(NAME)));
        fs::write(exe_dir.join(NAME), "z").unwrap();
        assert_eq!(find(Some(&exe), &cwd), Some(exe_dir.join(NAME)));
        let _ = fs::remove_dir_all(&exe_dir);
        let _ = fs::remove_dir_all(&cwd);
    }
}
