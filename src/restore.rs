//! "Neu anfangen" (Strg+R on a write task): the file goes back to the course version
//! (`git checkout HEAD -- <path>`), his text is kept in the backup folder, and Strg+Z writes it
//! back. Git decides what "changed" means, so `core.autocrlf` (LF in the repository, CRLF on the
//! disk) never makes an untouched file look edited. Git is only reached through [`course::Git`];
//! the backup work is plain `std::fs`.

use crate::course::Git;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Local and quick; a stuck git must not hang the trainer.
const GIT_TIMEOUT: Duration = Duration::from_secs(10);

/// `<root>`-relative path of `file` with forward slashes, the form git takes.
pub fn repo_path(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    let parts = rel
        .components()
        .map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// "Neu anfangen" is offered only for a course file that git sees as changed against HEAD.
/// False for a folder that is no repository, a file that is not in HEAD, or a git that does not answer.
pub fn can_restore(git: &dyn Git, root: &Path, file: &Path) -> bool {
    let Some(rel) = repo_path(root, file) else { return false };
    match git.run(Some(root), &["diff", "--name-only", "HEAD", "--", &rel], Some(GIT_TIMEOUT)) {
        Ok(out) => out.ok && !out.stdout.trim().is_empty() && head_has(git, root, &rel),
        Err(_) => false,
    }
}

/// An untracked file is no `git diff` output, but a file deleted from HEAD's side cannot be restored either.
fn head_has(git: &dyn Git, root: &Path, rel: &str) -> bool {
    let spec = format!("HEAD:{rel}");
    git.run(Some(root), &["cat-file", "-e", &spec], Some(GIT_TIMEOUT)).is_ok_and(|o| o.ok)
}

/// `<home>/backup/<example>/<file>.<unix time>`; `.<unix time>-2`, `-3` … when one exists already.
pub fn backup_path(home: &Path, example: &str, file: &Path, unix: u64, n: u32) -> PathBuf {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let suffix = if n <= 1 { String::new() } else { format!("-{n}") };
    home.join("backup").join(example).join(format!("{name}.{unix}{suffix}"))
}

/// Writes `now` to a backup that did not exist before (two restores within one second do not collide).
fn write_backup(home: &Path, example: &str, file: &Path, unix: u64, now: &[u8]) -> Result<PathBuf, String> {
    for n in 1..1000 {
        let path = backup_path(home, example, file, unix, n);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(now).map_err(|e| e.to_string())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("zu viele Sicherungen".into())
}

/// Keeps the current bytes of `file` in a backup, then lets git put the course version back.
/// Returns the backup path, which [`undo`] reads back. A failed checkout leaves no backup behind.
pub fn restore(git: &dyn Git, root: &Path, file: &Path, home: &Path, example: &str, unix: u64) -> Result<PathBuf, String> {
    let rel = repo_path(root, file).ok_or_else(|| "keine Kursdatei".to_string())?;
    let now = std::fs::read(file).map_err(|e| e.to_string())?;
    let backup = write_backup(home, example, file, unix, &now)?;
    match git.run(Some(root), &["checkout", "HEAD", "--", &rel], Some(GIT_TIMEOUT)) {
        Ok(out) if out.ok => Ok(backup),
        _ => {
            let _ = std::fs::remove_file(&backup);
            Err("keine Kursfassung in git".into())
        }
    }
}

/// Strg+Z: the backup's bytes go back into `file`.
pub fn undo(backup: &Path, file: &Path) -> Result<(), String> {
    let text = std::fs::read(backup).map_err(|e| e.to_string())?;
    std::fs::write(file, text).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "restore_test.rs"]
mod tests;
