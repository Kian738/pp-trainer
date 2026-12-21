//! Compile cache in `<home>/build`: an unchanged file is never compiled twice, so Enter only
//! has to run the exe (about 0.1 s instead of 1 s of gcc).
//!
//! Layout per build: `<prefix>-<key>.exe` plus the sidecar `<prefix>-<key>.txt` that holds
//! the verdict and gcc's stderr. The key hashes source bytes, flags and path.

use crate::app::Job;
use crate::exec::{Compiled, GCC_FLAGS, Toolchain};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex};

/// Identifies one build. `DefaultHasher::new()` is fixed-key SipHash; fine for a local cache
/// (a different Rust version only means one extra compile).
pub fn key(src: &[u8], flags: &[&str], path: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    flags.hash(&mut h);
    path.hash(&mut h);
    // A change of the helper rebuilds every cached program.
    crate::exec::HELPER_SRC.hash(&mut h);
    // So does the UTF-8 manifest: programs built before it get built again.
    #[cfg(windows)]
    crate::exec::utf8::MANIFEST.hash(&mut h);
    h.finish()
}

/// `p.c` in `04.06i_integer_promotion` → `0406i_integer_promotion-p-<path hash>`. Stable across
/// edits, so old builds of the same file can be found and removed.
pub fn prefix(src: &Path) -> String {
    let mut h = DefaultHasher::new();
    src.hash(&mut h);
    let part = |p: Option<&std::ffi::OsStr>| {
        p.map(|s| s.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
            .unwrap_or_default()
    };
    let dir = part(src.parent().and_then(Path::file_name));
    format!("{dir}-{}-{:08x}", part(src.file_stem()), h.finish() as u32)
}

/// `<prefix>-<key>` plus the platform's executable suffix (`.exe` on Windows, none elsewhere).
pub fn exe_name(prefix: &str, key: u64) -> String {
    format!("{prefix}-{key:016x}{}", std::env::consts::EXE_SUFFIX)
}

/// A file in the build folder that is a program, not a sidecar verdict.
pub fn is_exe(path: &Path) -> bool {
    path.extension().is_none_or(|e| e != "txt") && path.to_string_lossy().ends_with(std::env::consts::EXE_SUFFIX)
}

/// Builds younger than this are never pruned: a run may be about to start them.
const PRUNE_AGE: std::time::Duration = std::time::Duration::from_secs(60);

/// The sidecar text: `ok` or `fail`, then gcc's stderr.
pub fn encode(c: &Compiled) -> String {
    format!("{}\n{}", if c.ok { "ok" } else { "fail" }, c.stderr)
}

/// Cache decision: a stored verdict is reused when it is a failure (nothing to run) or the
/// exe it promises is still there. Anything else is a miss.
pub fn decide(sidecar: Option<&str>, exe_exists: bool) -> Option<Compiled> {
    let text = sidecar?;
    let (verdict, stderr) = text.split_once('\n')?;
    match verdict {
        "ok" if exe_exists => Some(Compiled { ok: true, stderr: stderr.to_string() }),
        "fail" => Some(Compiled { ok: false, stderr: stderr.to_string() }),
        _ => None,
    }
}

/// Builds being made right now. A run that wants the exe of a running prebuild waits for it
/// instead of starting a second gcc on the same path.
static BUSY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static FREED: Condvar = Condvar::new();

struct Lock(PathBuf);

impl Lock {
    fn take(path: &Path) -> Lock {
        let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        while busy.iter().any(|p| p == path) {
            busy = FREED.wait(busy).unwrap_or_else(|e| e.into_inner());
        }
        busy.push(path.to_path_buf());
        Lock(path.to_path_buf())
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        BUSY.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| *p != self.0);
        FREED.notify_all();
    }
}

/// Makes sure the exe for the current content of `src` exists: from the cache, else by
/// compiling. Returns gcc's verdict and the exe path. An unreadable source is compiled
/// uncached (gcc reports it).
pub fn ensure(tc: &dyn Toolchain, src: &Path, build_dir: &Path) -> io::Result<(Compiled, PathBuf)> {
    let prefix = prefix(src);
    let bytes = std::fs::read(src).ok();
    let key = bytes.as_deref().map(|b| key(b, &GCC_FLAGS, src));
    let exe = build_dir.join(exe_name(&prefix, key.unwrap_or(0)));
    let side = exe.with_extension("txt");
    let _lock = Lock::take(&exe);
    if key.is_some() {
        let stored = std::fs::read_to_string(&side).ok();
        if let Some(hit) = decide(stored.as_deref(), exe.exists()) {
            return Ok((hit, exe));
        }
    }
    let helper = write_helper(build_dir)?;
    let compiled = tc.compile(src, &helper, &exe)?;
    if key.is_some() {
        // Exe first, verdict second: a verdict never promises an exe that is not there.
        let _ = std::fs::create_dir_all(build_dir);
        let _ = std::fs::write(&side, encode(&compiled));
        prune(build_dir, &prefix, &exe, PRUNE_AGE);
    }
    Ok((compiled, exe))
}

/// The helper translation unit in the build folder, written once (again when its text changed).
fn write_helper(build_dir: &Path) -> io::Result<PathBuf> {
    let path = build_dir.join(crate::exec::HELPER_NAME);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(crate::exec::HELPER_SRC) {
        std::fs::create_dir_all(build_dir)?;
        std::fs::write(&path, crate::exec::HELPER_SRC)?;
    }
    Ok(path)
}

/// Compiles only, never runs (programs may print or loop). Errors show up on Enter.
pub fn prebuild(tc: &dyn Toolchain, src: &Path, build_dir: &Path) {
    let _ = ensure(tc, &crate::exec::plain(src), &crate::exec::plain(build_dir));
}

/// Of a backlog of prebuild jobs only the newest pair matters (the example on screen and the
/// next one): older ones belong to examples he already paged past. Order is kept, so the one
/// on screen builds first.
pub fn latest(jobs: Vec<Job>) -> Vec<Job> {
    let mut out: Vec<Job> = Vec::new();
    for j in jobs.into_iter().rev() {
        if !out.iter().any(|o| o.path == j.path) {
            out.push(j);
        }
        if out.len() == 2 {
            break;
        }
    }
    out.reverse();
    out
}

/// Removes older builds of the same file; the one just made stays. A build that is being made
/// or is younger than `min_age` stays too: a run that already got its path may be about to
/// start it (the old prune deleted exactly such an exe when a prebuild of a newer edit ended).
fn prune(build_dir: &Path, prefix: &str, keep_exe: &Path, min_age: std::time::Duration) {
    let Ok(entries) = std::fs::read_dir(build_dir) else { return };
    let keep = keep_exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let head = format!("{prefix}-");
    let busy: Vec<PathBuf> = BUSY.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for e in entries.flatten() {
        let path = e.path();
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if !stem.starts_with(&head) || stem == keep {
            continue;
        }
        let young = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|age| age < min_age);
        let in_use = busy.iter().any(|b| b.file_stem().is_some_and(|s| s.to_string_lossy() == stem));
        if !young && !in_use {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_changes_with_source_flags_and_path() {
        let p = Path::new("/a/p.c");
        let base = key(b"int main(){}", &GCC_FLAGS, p);
        assert_eq!(base, key(b"int main(){}", &GCC_FLAGS, p));
        assert_ne!(base, key(b"int main(){ }", &GCC_FLAGS, p));
        assert_ne!(base, key(b"int main(){}", &["-O2"], p));
        assert_ne!(base, key(b"int main(){}", &GCC_FLAGS, Path::new("/b/p.c")));
    }

    #[test]
    fn hit_and_miss_decisions() {
        assert_eq!(decide(None, true), None);
        assert_eq!(decide(Some("ok\nwarn"), false), None, "exe is gone");
        assert_eq!(decide(Some("ok\nwarn"), true), Some(Compiled { ok: true, stderr: "warn".into() }));
        assert_eq!(decide(Some("fail\nerr"), false), Some(Compiled { ok: false, stderr: "err".into() }));
        assert_eq!(decide(Some("garbage"), true), None);
    }

    fn job(f: &str) -> Job {
        Job { id: 0, example: "e".into(), file: f.into(), path: PathBuf::from(f), stdin: None, args: vec![] }
    }

    #[test]
    fn a_backlog_shrinks_to_the_newest_pair_in_order() {
        let backlog: Vec<Job> = ["a", "b", "c", "d", "e", "f"].iter().map(|f| job(f)).collect();
        let names: Vec<String> = latest(backlog).into_iter().map(|j| j.file).collect();
        assert_eq!(names, ["e", "f"]);
        assert_eq!(latest(vec![job("a")]).len(), 1);
        assert!(latest(vec![]).is_empty());
        let dup = latest(vec![job("a"), job("b"), job("a")]);
        assert_eq!(dup.iter().map(|j| j.file.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    }

    fn site(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pp-prune-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Regression: a prebuild of a newer edit deleted the exe a run had just been handed.
    #[test]
    fn prune_leaves_builds_that_are_young_or_being_made() {
        use std::time::Duration;
        let d = site("young");
        let (old, new, other) = (d.join("p-1.exe"), d.join("p-2.exe"), d.join("q-1.exe"));
        for f in [&old, &new, &other] {
            std::fs::write(f, "x").unwrap();
        }
        prune(&d, "p", &new, Duration::from_secs(3600));
        assert!(old.exists(), "younger than the minimum age: stays");
        let guard = Lock::take(&old);
        prune(&d, "p", &new, Duration::ZERO);
        assert!(old.exists(), "being made right now: stays");
        drop(guard);
        prune(&d, "p", &new, Duration::ZERO);
        assert!(!old.exists(), "old and idle: removed");
        assert!(new.exists() && other.exists(), "the new build and other files are never touched");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn verdict_round_trips() {
        let c = Compiled { ok: true, stderr: "p.c:1: warning: x\n".into() };
        assert_eq!(decide(Some(&encode(&c)), true), Some(c));
    }

    #[test]
    fn names_are_distinct_per_file() {
        assert_ne!(prefix(Path::new("/a/x/p1.c")), prefix(Path::new("/a/x/p2.c")));
        assert!(prefix(Path::new("/a/05.06m_ß/p.c")).starts_with("0506m_-p-"));
    }
}
