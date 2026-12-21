//! The course content from a private link: he pastes a link to a `content.zip` (the flat content
//! folder, task texts and figures) into the setup screen; pp downloads and unpacks it, and once a
//! day (the update check's gate) asks again with the ETag, so an unchanged zip costs one request.
//!
//! The link is a secret: it lives in `state.json` only. Errors and the screen name its host,
//! never the whole link. The download goes to a staging folder next to the content folder and is
//! unpacked there completely before any file moves into place.

use crate::bundle;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The ETag of the zip the content folder holds, inside the content folder: a wiped folder has
/// no ETag and is downloaded whole again.
pub const ETAG: &str = ".remote-etag";

/// A pasted or typed text that is a download link: `https://…`, or plain `http://` to this
/// machine (a local test server). One word, no spaces.
pub fn is_link(text: &str) -> bool {
    let t = text.trim().trim_matches(|c| c == '"' || c == '\'');
    let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"].iter().any(|p| t.starts_with(p));
    (t.starts_with("https://") || local) && t.len() > "https://".len() && !t.contains(char::is_whitespace)
}

/// The link as pp stores it: trimmed, quotes removed.
pub fn clean(text: &str) -> String {
    text.trim().trim_matches(|c| c == '"' || c == '\'').to_string()
}

/// The only part of a link pp ever shows: `gist.githubusercontent.com`.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if host.is_empty() { "Link" } else { host }
}

/// What a download brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Got {
    /// The server says the zip did not change (304).
    Unchanged,
    /// The zip is in the file; the server's ETag for it, if it sent one.
    Fresh { etag: Option<String> },
}

/// Why a download failed, without the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Status(u16),
    Timeout,
    Unreachable,
    TooBig,
    Other,
}

/// The network side: downloads `url` into `to`, following redirects; with `etag`, asks only for
/// a changed zip.
pub trait Link {
    fn fetch(&self, url: &str, etag: Option<&str>, to: &Path) -> Result<Got, Failure>;
}

/// The German line for a failure, naming only the host.
pub fn describe(url: &str, f: Failure) -> String {
    let h = host(url);
    match f {
        Failure::Status(404) => format!("{h}: nicht gefunden (404), Link prüfen"),
        Failure::Status(401 | 403) => format!("{h}: kein Zugriff ({})", if f == Failure::Status(401) { 401 } else { 403 }),
        Failure::Status(n) => format!("{h}: Fehler {n}"),
        Failure::Timeout => format!("{h}: keine Antwort"),
        Failure::Unreachable => format!("{h}: nicht erreichbar (offline?)"),
        Failure::TooBig => format!("{h}: Datei zu groß"),
        Failure::Other => format!("{h}: Download fehlgeschlagen"),
    }
}

/// The staging folder, next to the content folder (same drive, so files are renamed into place).
pub fn staging(dest: &Path) -> PathBuf {
    let name = dest.file_name().map_or("content".into(), |n| n.to_string_lossy().into_owned());
    dest.with_file_name(format!(".{name}-download"))
}

/// Downloads the zip behind `url` and puts its files into `dest`. `Ok(Some(tasks))`: new content
/// with this many task texts; `Ok(None)`: unchanged since the last time.
pub fn refresh(link: &dyn Link, url: &str, dest: &Path) -> Result<Option<usize>, String> {
    let etag = fs::read_to_string(dest.join(ETAG)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let stage = staging(dest);
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
    let result = refresh_in(link, url, etag.as_deref(), dest, &stage);
    let _ = fs::remove_dir_all(&stage);
    result
}

fn refresh_in(link: &dyn Link, url: &str, etag: Option<&str>, dest: &Path, stage: &Path) -> Result<Option<usize>, String> {
    let zip = stage.join(bundle::NAME);
    let new_etag = match link.fetch(url, etag, &zip).map_err(|f| describe(url, f))? {
        Got::Unchanged => return Ok(None),
        Got::Fresh { etag } => etag,
    };
    let bytes = fs::read(&zip).map_err(|e| e.to_string())?;
    check_names(&bytes)?;
    let files = stage.join("files");
    let tasks = match bundle::unpack(std::io::Cursor::new(bytes), &files)? {
        bundle::Outcome::Installed { tasks, .. } => tasks,
        bundle::Outcome::Same => 0,
    };
    fs::create_dir_all(dest).map_err(|e| format!("{}: {e}", dest.display()))?;
    for entry in fs::read_dir(&files).map_err(|e| e.to_string())?.flatten() {
        fs::rename(entry.path(), dest.join(entry.file_name())).map_err(|e| format!("{}: {e}", entry.file_name().to_string_lossy()))?;
    }
    match new_etag {
        Some(tag) => fs::write(dest.join(ETAG), tag).map_err(|e| e.to_string())?,
        None => {
            let _ = fs::remove_file(dest.join(ETAG));
        }
    }
    Ok(Some(tasks))
}

/// A zip with a `..` in any entry name is refused whole: it was not made by zipping the folder.
fn check_names(bytes: &[u8]) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| "Download ist kein lesbares Zip".to_string())?;
    for i in 0..archive.len() {
        let entry = archive.by_index_raw(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?;
        if name.split(['/', '\\']).any(|part| part == "..") {
            return Err("Zip enthält einen Pfad mit „..“ und wird nicht entpackt".into());
        }
    }
    Ok(())
}

/// Reads at most `limit` bytes from `body` into `to`; more is [`Failure::TooBig`].
pub fn save_capped(body: impl Read, to: &Path, limit: u64) -> Result<(), Failure> {
    let mut out = fs::File::create(to).map_err(|_| Failure::Other)?;
    let copied = std::io::copy(&mut body.take(limit + 1), &mut out).map_err(|_| Failure::Unreachable)?;
    if copied > limit {
        return Err(Failure::TooBig);
    }
    Ok(())
}

/// Marks that the daily check brought new content: the next start says "Skript aktualisiert".
/// (The running trainer has read its texts already; they change at the next start.)
pub const NEWS: &str = ".remote-new";

/// "Skript aktualisiert" once, after the daily check brought new content.
pub fn take_news(dest: &Path) -> Option<&'static str> {
    fs::remove_file(dest.join(NEWS)).is_ok().then_some("Skript aktualisiert")
}

/// The daily check in the background: new content leaves the [`NEWS`] mark. Silent on failure.
pub fn check_in_background(url: String, dest: PathBuf) {
    std::thread::spawn(move || {
        if let Ok(Some(_)) = refresh(&HttpLink::new(), &url, &dest) {
            let _ = fs::write(dest.join(NEWS), "");
        }
    });
}

/// The biggest content zip pp takes (the real one is ~3 MB).
const LIMIT: u64 = 256 * 1024 * 1024;

/// The real network: ureq with the update check's TLS; follows redirects (a secret gist's raw
/// link redirects) and takes no status as an error, so 304 and 404 are told apart here.
pub struct HttpLink {
    agent: ureq::Agent,
}

impl HttpLink {
    pub fn new() -> HttpLink {
        let secs = std::time::Duration::from_secs;
        HttpLink { agent: crate::update::real::agent(None, Some(secs(10)), Some(secs(300)), false) }
    }
}

impl Default for HttpLink {
    fn default() -> Self {
        HttpLink::new()
    }
}

impl Link for HttpLink {
    fn fetch(&self, url: &str, etag: Option<&str>, to: &Path) -> Result<Got, Failure> {
        let mut req = self.agent.get(url);
        if let Some(tag) = etag {
            req = req.header("If-None-Match", tag);
        }
        // Only the kind of error is kept: ureq's message can carry the whole link.
        let resp = req.call().map_err(|e| match e {
            ureq::Error::Timeout(_) => Failure::Timeout,
            ureq::Error::StatusCode(n) => Failure::Status(n),
            ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Tls(_) => Failure::Unreachable,
            _ => Failure::Other,
        })?;
        match resp.status().as_u16() {
            304 => return Ok(Got::Unchanged),
            200 => {}
            n => return Err(Failure::Status(n)),
        }
        let etag = resp.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
        save_capped(resp.into_body().into_reader(), to, LIMIT)?;
        Ok(Got::Fresh { etag })
    }
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
