//! UTF-8 argv for programs built with MinGW on Windows.
//!
//! A MinGW program gets `argv` in the ANSI code page (CP1252), so `fünf` arrives as byte 0xFC.
//! Windows 10 1903+ switches a process to UTF-8 when its manifest says
//! `<activeCodePage>UTF-8</activeCodePage>`; we embed that manifest with `windres`. Without
//! `windres` (or on another system) nothing changes, and [`decode`] reads what the program
//! printed back through the ANSI code page instead of turning it into U+FFFD.

use std::path::{Path, PathBuf};

/// The application manifest of every program pp builds on Windows.
pub const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
"#;
/// Resource script: type 24 (RT_MANIFEST), id 1 (CREATEPROCESS_MANIFEST_RESOURCE_ID).
pub const RC: &str = "1 24 \"pp.manifest\"\n";
pub const MANIFEST_NAME: &str = "pp.manifest";
pub const RC_NAME: &str = "pp.rc";
pub const OBJ_NAME: &str = "pp_manifest.o";

/// Stdout/stderr bytes as text: UTF-8 as is; bytes that are not UTF-8 are read in the ANSI code
/// page on Windows (U+FFFD elsewhere), so `f\xFCnf` becomes `fünf`.
pub fn decode(bytes: &[u8]) -> String {
    decode_with(bytes, ansi_to_string)
}

fn decode_with(bytes: &[u8], ansi: impl Fn(&[u8]) -> Option<String>) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        let bad = chunk.invalid();
        if !bad.is_empty() {
            match ansi(bad) {
                Some(s) => out.push_str(&s),
                None => out.push('\u{FFFD}'),
            }
        }
    }
    out
}

#[cfg(windows)]
mod sys {
    unsafe extern "system" {
        pub fn MultiByteToWideChar(cp: u32, flags: u32, src: *const u8, n: i32, dst: *mut u16, m: i32) -> i32;
    }
}

/// `bytes` in code page `cp` (0 = the ANSI code page); `None` when Windows cannot convert.
#[cfg(windows)]
pub fn code_page_to_string(bytes: &[u8], cp: u32) -> Option<String> {
    let n = i32::try_from(bytes.len()).ok()?;
    // SAFETY: both calls only read `bytes` and write into `buf` of the size the first call asked for.
    unsafe {
        let need = sys::MultiByteToWideChar(cp, 0, bytes.as_ptr(), n, std::ptr::null_mut(), 0);
        if need <= 0 {
            return None;
        }
        let mut buf = vec![0u16; need as usize];
        let got = sys::MultiByteToWideChar(cp, 0, bytes.as_ptr(), n, buf.as_mut_ptr(), need);
        (got > 0).then(|| String::from_utf16_lossy(&buf[..got as usize]))
    }
}

#[cfg(windows)]
fn ansi_to_string(bytes: &[u8]) -> Option<String> {
    code_page_to_string(bytes, 0)
}

#[cfg(not(windows))]
fn ansi_to_string(_: &[u8]) -> Option<String> {
    None
}

/// The `windres` that belongs to `cc`, when `cc` builds for MinGW on Windows. Asked once per
/// compiler (it starts processes). `None` everywhere else: pp then behaves as before.
pub fn windres_for(cc: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
        let cache = CACHE.get_or_init(Default::default);
        if let Some(hit) = cache.lock().ok()?.get(cc) {
            return hit.clone();
        }
        let found = probe(cc);
        cache.lock().ok()?.insert(cc.to_string(), found.clone());
        found
    }
    #[cfg(not(windows))]
    {
        let _ = cc;
        None
    }
}

#[cfg(windows)]
fn probe(cc: &str) -> Option<PathBuf> {
    use std::process::{Command, Stdio};
    let out = Command::new(cc).arg("-dumpmachine").stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    // Cygwin and MSVC-target compilers are not MinGW: Cygwin converts argv itself.
    if !String::from_utf8_lossy(&out.stdout).to_lowercase().contains("mingw") {
        return None;
    }
    let beside = locate(cc).and_then(|p| p.parent().map(|d| d.join("windres.exe")));
    beside.filter(|p| p.is_file()).or_else(|| locate("windres"))
}

/// A program's full path: `name` itself when it has a folder, else the first match on PATH.
#[cfg(windows)]
fn locate(name: &str) -> Option<PathBuf> {
    let with_ext = |p: PathBuf| if p.extension().is_some() { p } else { p.with_extension("exe") };
    let direct = Path::new(name);
    if direct.components().count() > 1 {
        return Some(with_ext(direct.to_path_buf())).filter(|p| p.is_file());
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| with_ext(d.join(name))).find(|p| p.is_file())
}

/// Compiles the manifest into `dir/pp_manifest.o` with `windres` and returns it. `None` when
/// anything fails: the build then goes on without it.
pub fn manifest_object(windres: &Path, dir: &Path) -> Option<PathBuf> {
    use std::process::{Command, Stdio};
    let obj = dir.join(OBJ_NAME);
    if obj.is_file() && std::fs::read_to_string(dir.join(MANIFEST_NAME)).ok().as_deref() == Some(MANIFEST) {
        return Some(obj);
    }
    std::fs::write(dir.join(MANIFEST_NAME), MANIFEST).ok()?;
    std::fs::write(dir.join(RC_NAME), RC).ok()?;
    // Own name first, then rename: two builds in one folder never see a half-written object.
    let tmp = dir.join(format!("{OBJ_NAME}.{}.tmp", std::process::id()));
    // windres runs `gcc -E` on the script; the compiler's folder must be findable.
    let old = std::env::var_os("PATH")?;
    let dirs = windres.parent().into_iter().map(Path::to_path_buf).chain(std::env::split_paths(&old));
    let path = std::env::join_paths(dirs).ok()?;
    let ok = Command::new(windres)
        .args(["-O", "coff", "-i", RC_NAME, "-o"])
        .arg(&tmp)
        .current_dir(dir)
        .env("PATH", path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return None;
    }
    std::fs::rename(&tmp, &obj).ok().map(|_| obj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_asks_for_utf8_and_rc_embeds_it_as_the_process_manifest() {
        assert!(MANIFEST.contains("<activeCodePage xmlns=\"http://schemas.microsoft.com/SMI/2019/WindowsSettings\">UTF-8</activeCodePage>"));
        assert_eq!(RC, "1 24 \"pp.manifest\"\n");
    }

    #[test]
    fn utf8_is_kept_and_bad_bytes_go_through_the_given_code_page() {
        assert_eq!(decode_with("fünf ✓".as_bytes(), |_| None), "fünf ✓");
        assert_eq!(decode_with(b"f\xFCnf", |_| None), "f\u{FFFD}nf", "no ANSI reader: replacement char as before");
        // UTF-8 text and an ANSI byte in one output: each part is read as what it is.
        let bytes = [b"ae ".as_slice(), "ä".as_bytes(), b" f", &[0xFC], b"nf"].concat();
        assert_eq!(decode_with(&bytes, |b| Some(b.iter().map(|&c| c as char).collect())), "ae ä fünf");
    }

    #[cfg(windows)]
    #[test]
    fn cp1252_bytes_become_text() {
        assert_eq!(code_page_to_string(b"f\xFCnf", 1252).as_deref(), Some("fünf"));
        assert_eq!(decode_with(b"f\xFCnf", |b| code_page_to_string(b, 1252)), "fünf");
    }

    #[cfg(not(windows))]
    #[test]
    fn other_systems_find_no_windres() {
        assert_eq!(windres_for("gcc"), None);
    }
}
