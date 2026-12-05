//! Watching the course repo. Saving a `.c` file in VS Code reruns it; new folders after
//! `git pull` show up without a restart.

use crate::app::Change;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc::Sender;

/// Starts a recursive watch; events go to `tx`. Keep the returned watcher alive.
pub fn start(root: &Path, tx: Sender<Event>) -> notify::Result<RecommendedWatcher> {
    let mut w = notify::recommended_watcher(move |res: notify::Result<Event>| {
        if let Ok(ev) = res {
            let _ = tx.send(ev);
        }
    })?;
    w.watch(root, RecursiveMode::Recursive)?;
    Ok(w)
}

/// Turns a batch of raw events into saved `.c` files and whether folders or files came or went.
pub fn changes(root: &Path, events: &[Event]) -> (Vec<Change>, bool) {
    let mut out = Vec::new();
    let mut structure = false;
    for ev in events {
        let created_or_removed = matches!(
            ev.kind,
            EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(notify::event::ModifyKind::Name(_))
        );
        if !matches!(ev.kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(_) | EventKind::Any) {
            continue;
        }
        for p in &ev.paths {
            let Ok(rel) = p.strip_prefix(root) else { continue };
            let parts: Vec<String> = rel.iter().map(|s| s.to_string_lossy().into_owned()).collect();
            let is_c = parts.last().is_some_and(|f| f.to_lowercase().ends_with(".c"));
            match parts.as_slice() {
                [dir] if !dir.starts_with('.') && created_or_removed => structure = true,
                [dir, file] if is_c && !dir.starts_with('.') => {
                    if created_or_removed {
                        structure = true;
                    }
                    if !matches!(ev.kind, EventKind::Remove(_)) {
                        out.push(Change { dir: dir.clone(), file: file.clone() });
                    }
                }
                _ => {}
            }
        }
    }
    (out, structure)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, DataChange, ModifyKind, RemoveKind};
    use std::path::PathBuf;

    fn ev(kind: EventKind, path: &str) -> Event {
        Event::new(kind).add_path(PathBuf::from("/pp").join(path))
    }

    #[test]
    fn a_save_is_a_change() {
        let (c, s) = changes(
            Path::new("/pp"),
            &[ev(EventKind::Modify(ModifyKind::Data(DataChange::Any)), "04.06i_integer_promotion/p.c")],
        );
        assert_eq!(c, [Change { dir: "04.06i_integer_promotion".into(), file: "p.c".into() }]);
        assert!(!s);
    }

    #[test]
    fn builds_git_and_reads_are_ignored() {
        let (c, s) = changes(
            Path::new("/pp"),
            &[
                ev(EventKind::Create(CreateKind::File), "04.06i_integer_promotion/p.exe"),
                ev(EventKind::Modify(ModifyKind::Any), ".git/index"),
                ev(EventKind::Modify(ModifyKind::Any), ".vscode/x.c"),
                ev(EventKind::Access(AccessKind::Any), "04.06i_integer_promotion/p.c"),
            ],
        );
        assert!(c.is_empty() && !s);
    }

    #[test]
    fn new_and_removed_folders_are_structure() {
        let (_, s) = changes(Path::new("/pp"), &[ev(EventKind::Create(CreateKind::Folder), "05.07a_neu")]);
        assert!(s);
        let (c, s) = changes(Path::new("/pp"), &[ev(EventKind::Remove(RemoveKind::File), "05.07a_neu/p.c")]);
        assert!(s && c.is_empty());
    }
}
