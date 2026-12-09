use super::apply::{Files, Install, Net, old, staging};
use super::real::{Disk, copy_from_tar};
use super::*;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

fn day(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, d).unwrap()
}

#[test]
fn versions_compare_by_number_not_by_text() {
    assert!(newer("v0.2.10", "0.2.9"));
    assert!(newer("v0.3.0", "0.2.9"));
    assert!(newer("1.0.0", "0.9.9"));
    assert!(!newer("v0.2.2", "0.2.2"), "the same version is not newer");
    assert!(!newer("v0.2.1", "0.2.2"), "an older release never downgrades");
    assert!(!newer("v0.3.0-rc1", "0.2.2"), "a pre-release tag is not a version");
    assert!(!newer("latest", "0.2.2"));
    assert_eq!(parse_version("v1.2.3.4"), None);
    assert_eq!(bare("v0.2.3"), "0.2.3");
}

#[test]
fn asset_names_follow_the_release_workflow() {
    assert_eq!(asset_name("pp", "x86_64-pc-windows-msvc"), "pp-x86_64-pc-windows-msvc.zip");
    assert_eq!(asset_name("pp-import", "aarch64-apple-darwin"), "pp-import-aarch64-apple-darwin.tar.gz");
    assert_eq!(asset_name("pp", "aarch64-unknown-linux-gnu"), "pp-aarch64-unknown-linux-gnu.tar.gz");
    assert_eq!(exe_file("pp-import", "x86_64-pc-windows-msvc"), "pp-import.exe");
    assert_eq!(exe_file("pp", "x86_64-unknown-linux-gnu"), "pp");
    assert!(!TARGET.is_empty(), "build.rs sets the target");
}

#[test]
fn the_check_runs_once_a_day() {
    assert!(due(None, day(8)), "never checked");
    assert!(!due(Some(day(8)), day(8)));
    assert!(due(Some(day(7)), day(8)));
}

#[test]
fn opt_out_needs_a_value() {
    assert!(!opted_out(None));
    assert!(!opted_out(Some(std::ffi::OsStr::new(""))));
    assert!(opted_out(Some(std::ffi::OsStr::new("1"))));
}

#[test]
fn dev_builds_and_cargo_installs_are_left_alone() {
    let none = |_: &Path| false;
    assert!(foreign(Path::new("/src/pp-trainer/target/debug/pp"), &none));
    assert!(foreign(Path::new("/src/pp-trainer/target/x86_64-unknown-linux-gnu/release/pp"), &none));
    assert!(foreign(Path::new("/home/k/.cargo/bin/pp"), &none));
    // A shared CARGO_TARGET_DIR is known by its CACHEDIR.TAG, a custom CARGO_HOME by .crates.toml.
    let tag = |p: &Path| p == Path::new("/c/shared/CACHEDIR.TAG");
    assert!(foreign(Path::new("/c/shared/release/pp.exe"), &tag));
    let crates = |p: &Path| p == Path::new("/opt/cargo/.crates.toml");
    assert!(foreign(Path::new("/opt/cargo/bin/pp"), &crates));
    assert!(!foreign(Path::new("/home/k/bin/pp"), &none), "a downloaded pp updates");
    assert!(!foreign(Path::new("C:/Users/k/pp/pp.exe"), &none));
}

#[test]
fn the_news_is_shown_once_and_only_by_the_new_version() {
    let mut memo = Memo { checked: Some(day(8)), updated_to: Some("0.2.3".into()) };
    assert_eq!(memo.take_news("0.2.3").as_deref(), Some("Aktualisiert auf 0.2.3"));
    assert_eq!(memo.take_news("0.2.3"), None, "once");
    assert_eq!(memo.checked, Some(day(8)), "the gate stays");
    let mut stale = Memo { checked: None, updated_to: Some("0.2.3".into()) };
    assert_eq!(stale.take_news("0.2.2"), None, "the swap did not happen: no false news");
    assert_eq!(stale.updated_to, None, "and the mark is gone");
}

#[test]
fn memo_survives_a_round_trip_and_a_broken_file() {
    let dir = std::env::temp_dir().join(format!("pp-update-memo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("update.json");
    assert_eq!(Memo::load(&path), Memo::default());
    let memo = Memo { checked: Some(day(8)), updated_to: Some("0.2.3".into()) };
    memo.save(&path);
    assert_eq!(Memo::load(&path), memo);
    std::fs::write(&path, "{kaputt").unwrap();
    assert_eq!(Memo::load(&path), Memo::default());
    let _ = std::fs::remove_dir_all(&dir);
}

const WIN: &str = "x86_64-pc-windows-msvc";
const LINUX: &str = "x86_64-unknown-linux-gnu";

fn release(tag: &str, assets: &[&str]) -> String {
    let assets: Vec<String> = assets.iter().map(|a| format!(r#"{{"name":"{a}","browser_download_url":"https://dl/{a}","size":1}}"#)).collect();
    format!(r#"{{"tag_name":"{tag}","draft":false,"assets":[{}]}}"#, assets.join(","))
}

struct FakeNet {
    json: Result<String, String>,
    fail: Option<&'static str>,
    got: RefCell<Vec<String>>,
}

impl Net for FakeNet {
    fn latest(&self) -> Result<String, String> {
        self.json.clone()
    }
    fn download(&self, url: &str, _: &Path) -> Result<(), String> {
        self.got.borrow_mut().push(url.to_string());
        if self.fail.is_some_and(|f| url.ends_with(f)) { Err("Verbindung abgebrochen".into()) } else { Ok(()) }
    }
}

fn net(json: String) -> FakeNet {
    FakeNet { json: Ok(json), fail: None, got: RefCell::new(Vec::new()) }
}

/// A folder as a set of paths; every operation is logged.
#[derive(Default)]
struct FakeFiles {
    present: RefCell<BTreeSet<PathBuf>>,
    log: RefCell<Vec<String>>,
    /// Renames from this path fail (the new file is still held by a virus scanner, say).
    locked: Option<PathBuf>,
}

impl FakeFiles {
    fn with(paths: &[&str]) -> FakeFiles {
        let f = FakeFiles::default();
        f.present.borrow_mut().extend(paths.iter().map(PathBuf::from));
        f
    }
    fn has(&self, p: &str) -> bool {
        self.present.borrow().contains(Path::new(p))
    }
    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

impl Files for FakeFiles {
    fn exists(&self, p: &Path) -> bool {
        self.present.borrow().contains(Path::new(&s(p)))
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        if self.locked.as_deref().is_some_and(|l| s(l) == s(from)) {
            return Err(io::Error::other("locked"));
        }
        self.log.borrow_mut().push(format!("mv {} {}", s(from), s(to)));
        let mut set = self.present.borrow_mut();
        set.remove(Path::new(&s(from)));
        set.insert(PathBuf::from(s(to)));
        Ok(())
    }
    fn remove(&self, p: &Path) -> io::Result<()> {
        self.log.borrow_mut().push(format!("rm {}", s(p)));
        self.present.borrow_mut().retain(|q| !s(q).starts_with(&s(p)));
        Ok(())
    }
    fn create_dir(&self, p: &Path) -> io::Result<()> {
        self.present.borrow_mut().insert(PathBuf::from(s(p)));
        Ok(())
    }
    fn unpack(&self, archive: &Path, entry: &str, dest: &Path) -> Result<(), String> {
        self.log.borrow_mut().push(format!("unpack {} {entry}", s(archive)));
        self.present.borrow_mut().insert(PathBuf::from(s(dest)));
        Ok(())
    }
}

fn install(target: &str, aside: bool) -> Install {
    Install { dir: PathBuf::from("/pp"), target: target.into(), aside }
}

#[test]
fn windows_renames_the_running_exe_aside_and_puts_the_new_one_in_place() {
    let files = FakeFiles::with(&["/pp/pp.exe"]);
    let n = net(release("v0.2.3", &["pp-x86_64-pc-windows-msvc.zip", "pp-import-x86_64-pc-windows-msvc.zip"]));
    assert_eq!(install(WIN, true).update(&n, &files, "0.2.2"), Ok(Some("0.2.3".into())));
    assert_eq!(*n.got.borrow(), ["https://dl/pp-x86_64-pc-windows-msvc.zip"], "no pp-import next to pp: not downloaded");
    let log = files.log();
    assert!(log.contains(&"unpack /pp/.pp-update/pp-x86_64-pc-windows-msvc.zip pp.exe".into()));
    let aside = log.iter().position(|l| l == "mv /pp/pp.exe /pp/pp.exe.old").expect("moved aside");
    let into = log.iter().position(|l| l == "mv /pp/.pp-update/pp.exe /pp/pp.exe").expect("put in place");
    assert!(aside < into);
    assert!(files.has("/pp/pp.exe") && files.has("/pp/pp.exe.old"));
    assert!(!files.has("/pp/.pp-update"), "staging is removed");
}

#[test]
fn unix_renames_the_new_binary_over_the_old() {
    let files = FakeFiles::with(&["/pp/pp"]);
    let n = net(release("v0.2.3", &["pp-x86_64-unknown-linux-gnu.tar.gz"]));
    assert_eq!(install(LINUX, false).update(&n, &files, "0.2.2"), Ok(Some("0.2.3".into())));
    assert!(files.log().contains(&"mv /pp/.pp-update/pp /pp/pp".into()));
    assert!(!files.has("/pp/pp.old"));
}

#[test]
fn pp_import_next_to_pp_is_updated_too_and_first() {
    let files = FakeFiles::with(&["/pp/pp.exe", "/pp/pp-import.exe"]);
    let n = net(release("v0.2.3", &["pp-x86_64-pc-windows-msvc.zip", "pp-import-x86_64-pc-windows-msvc.zip"]));
    assert_eq!(install(WIN, true).update(&n, &files, "0.2.2"), Ok(Some("0.2.3".into())));
    assert_eq!(n.got.borrow().len(), 2);
    let log = files.log();
    let import = log.iter().position(|l| l == "mv /pp/.pp-update/pp-import.exe /pp/pp-import.exe").unwrap();
    let pp = log.iter().position(|l| l == "mv /pp/.pp-update/pp.exe /pp/pp.exe").unwrap();
    assert!(import < pp);
}

#[test]
fn a_target_without_pp_import_updates_pp_alone() {
    let files = FakeFiles::with(&["/pp/pp", "/pp/pp-import"]);
    let n = net(release("v0.2.3", &["pp-aarch64-unknown-linux-gnu.tar.gz"]));
    assert_eq!(install("aarch64-unknown-linux-gnu", false).update(&n, &files, "0.2.2"), Ok(Some("0.2.3".into())));
    assert_eq!(n.got.borrow().len(), 1);
}

#[test]
fn nothing_newer_or_no_archive_for_this_target_touches_nothing() {
    for (json, current) in [(release("v0.2.2", &["pp-x86_64-pc-windows-msvc.zip"]), "0.2.2"), (release("v0.2.3", &["pp-aarch64-apple-darwin.tar.gz"]), "0.2.2")] {
        let files = FakeFiles::with(&["/pp/pp.exe"]);
        let n = net(json);
        assert_eq!(install(WIN, true).update(&n, &files, current), Ok(None));
        assert!(n.got.borrow().is_empty() && files.log().is_empty());
    }
}

#[test]
fn offline_or_garbage_is_an_error_and_touches_nothing() {
    let files = FakeFiles::with(&["/pp/pp.exe"]);
    let offline = FakeNet { json: Err("dns".into()), fail: None, got: RefCell::new(Vec::new()) };
    assert!(install(WIN, true).update(&offline, &files, "0.2.2").is_err());
    assert!(install(WIN, true).update(&net("<html>".into()), &files, "0.2.2").is_err());
    assert!(files.log().is_empty());
}

#[test]
fn a_failed_download_replaces_nothing() {
    let files = FakeFiles::with(&["/pp/pp.exe", "/pp/pp-import.exe"]);
    let mut n = net(release("v0.2.3", &["pp-x86_64-pc-windows-msvc.zip", "pp-import-x86_64-pc-windows-msvc.zip"]));
    n.fail = Some("pp-x86_64-pc-windows-msvc.zip");
    assert!(install(WIN, true).update(&n, &files, "0.2.2").is_err());
    assert!(files.log().iter().all(|l| !l.starts_with("mv")), "the big pp-import download is not swapped alone: {:?}", files.log());
    assert!(!files.has("/pp/.pp-update"), "the half download is removed");
}

#[test]
fn a_locked_target_puts_the_old_binary_back() {
    let mut files = FakeFiles::with(&["/pp/pp.exe"]);
    files.locked = Some(PathBuf::from("/pp/.pp-update/pp.exe"));
    let n = net(release("v0.2.3", &["pp-x86_64-pc-windows-msvc.zip"]));
    // The rename aside works, the rename in fails, the old one returns.
    assert!(install(WIN, true).update(&n, &files, "0.2.2").is_err());
    assert!(files.has("/pp/pp.exe") && !files.has("/pp/pp.exe.old"), "pp is never missing: {:?}", files.log());
}

#[test]
fn cleanup_removes_the_old_binaries_and_a_half_download() {
    let files = FakeFiles::with(&["/pp/pp.exe", "/pp/pp.exe.old", "/pp/pp-import.exe.old", "/pp/.pp-update", "/pp/.pp-update/x.zip"]);
    install(WIN, true).cleanup(&files);
    assert!(files.has("/pp/pp.exe"));
    assert!(!files.has("/pp/pp.exe.old") && !files.has("/pp/pp-import.exe.old") && !files.has("/pp/.pp-update"));
    assert_eq!(s(&old(Path::new("/pp/pp.exe"))), "/pp/pp.exe.old");
    assert_eq!(s(&staging(Path::new("/pp"))), "/pp/.pp-update");
}

#[test]
fn the_real_release_answer_is_read() {
    // Shape of api.github.com/repos/Kian738/pp-trainer/releases/latest (trimmed).
    let json = r#"{"url":"x","tag_name":"v0.2.2","name":"v0.2.2","draft":false,"prerelease":false,
        "assets":[{"name":"pp-x86_64-pc-windows-msvc.zip","size":4000000,
        "browser_download_url":"https://github.com/Kian738/pp-trainer/releases/download/v0.2.2/pp-x86_64-pc-windows-msvc.zip"}]}"#;
    let r = Release::parse(json).unwrap();
    assert_eq!(r.tag_name, "v0.2.2");
    assert!(r.url("pp-x86_64-pc-windows-msvc.zip").unwrap().ends_with("/v0.2.2/pp-x86_64-pc-windows-msvc.zip"));
    assert_eq!(r.url("pp-import-x86_64-pc-windows-msvc.zip"), None);
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pp-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_tar_gz_like_the_workflow_builds_is_unpacked() {
    let dir = scratch("tar");
    // `tar -czf pp-<target>.tar.gz -C dist pp`: the binary at the top level.
    let archive = dir.join("pp-x86_64-unknown-linux-gnu.tar.gz");
    {
        let gz = flate2::write::GzEncoder::new(std::fs::File::create(&archive).unwrap(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        let body = b"new pp";
        let mut h = tar::Header::new_gnu();
        h.set_size(body.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        tar.append_data(&mut h, "./pp", &body[..]).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
    }
    let dest = dir.join("pp.new");
    Disk.unpack(&archive, "pp", &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"new pp");
    let mut sink = Vec::new();
    let gz = flate2::read::GzDecoder::new(std::fs::File::open(&archive).unwrap());
    assert!(copy_from_tar(gz, "pp-import", &mut sink).is_err(), "a missing member is an error");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_zip_like_the_workflow_builds_is_unpacked() {
    use std::io::Write;
    let dir = scratch("zip");
    let archive = dir.join("pp-x86_64-pc-windows-msvc.zip");
    {
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&archive).unwrap());
        zip.start_file("pp.exe", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"new pp.exe").unwrap();
        zip.finish().unwrap();
    }
    let dest = dir.join("pp.exe.new");
    Disk.unpack(&archive, "pp.exe", &dest).unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), b"new pp.exe");
    assert!(Disk.unpack(&archive, "pp-import.exe", &dir.join("x")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
