//! The real network (ureq with rustls on ring: pure Rust plus a little C that cross-builds for
//! aarch64 with the plain gcc, no cmake, no OpenSSL) and the real file system, plus the start-up
//! glue: clean up, show the news once, start the background check.

use super::apply::{Files, Install, Net};
use super::{LATEST, Memo, OPT_OUT, TARGET, VERSION, due, foreign, opted_out};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Offline or a slow network: the release question gives up after this.
const ASK_TIMEOUT: Duration = Duration::from_secs(5);
/// Connecting for a download; the body itself (pp-import is ~125 MB) may take long.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const BODY_TIMEOUT: Duration = Duration::from_secs(60 * 60);

pub struct Http {
    ask: ureq::Agent,
    fetch: ureq::Agent,
}

/// An HTTPS client with pp's TLS and user agent. `status_errors`: a 4xx/5xx answer is an error
/// (off where the caller tells 304 and 404 apart itself).
// ring is deprecated in rustls only for lacking post-quantum key exchange; GitHub speaks the
// classic one too, and ring keeps pp small and the aarch64 cross build free of cmake.
#[allow(deprecated)]
pub fn agent(global: Option<Duration>, connect: Option<Duration>, body: Option<Duration>, status_errors: bool) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .user_agent(format!("pp-trainer/{VERSION}"))
        .timeout_global(global)
        .timeout_connect(connect)
        .timeout_recv_body(body)
        .http_status_as_error(status_errors)
        .build()
        .new_agent()
}

impl Http {
    pub fn new() -> Http {
        Http { ask: agent(Some(ASK_TIMEOUT), Some(ASK_TIMEOUT), None, true), fetch: agent(None, Some(CONNECT_TIMEOUT), Some(BODY_TIMEOUT), true) }
    }
}

impl Default for Http {
    fn default() -> Self {
        Http::new()
    }
}

impl Net for Http {
    fn latest(&self) -> Result<String, String> {
        let mut resp = self.ask.get(LATEST).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
        resp.body_mut().read_to_string().map_err(|e| e.to_string())
    }

    fn download(&self, url: &str, to: &Path) -> Result<(), String> {
        let resp = self.fetch.get(url).call().map_err(|e| e.to_string())?;
        let mut body = resp.into_body().into_reader();
        let mut out = File::create(to).map_err(|e| e.to_string())?;
        io::copy(&mut body, &mut out).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())
    }
}

pub struct Disk;

impl Files for Disk {
    fn exists(&self, p: &Path) -> bool {
        p.exists()
    }

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn remove(&self, p: &Path) -> io::Result<()> {
        if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }
    }

    fn create_dir(&self, p: &Path) -> io::Result<()> {
        std::fs::create_dir_all(p)
    }

    fn unpack(&self, archive: &Path, entry: &str, dest: &Path) -> Result<(), String> {
        let file = File::open(archive).map_err(|e| e.to_string())?;
        let name = archive.to_string_lossy();
        let mut out = File::create(dest).map_err(|e| e.to_string())?;
        if name.ends_with(".zip") {
            let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            let mut member = zip.by_name(entry).map_err(|e| format!("{entry}: {e}"))?;
            io::copy(&mut member, &mut out).map_err(|e| e.to_string())?;
        } else {
            copy_from_tar(flate2::read::GzDecoder::new(file), entry, &mut out)?;
        }
        out.sync_all().map_err(|e| e.to_string())?;
        drop(out);
        executable(dest).map_err(|e| e.to_string())
    }
}

/// Copies the member `entry` (at the archive's top level) out of a tar stream.
pub fn copy_from_tar(stream: impl Read, entry: &str, out: &mut impl io::Write) -> Result<(), String> {
    let mut tar = tar::Archive::new(stream);
    for item in tar.entries().map_err(|e| e.to_string())? {
        let mut item = item.map_err(|e| e.to_string())?;
        let path = item.path().map_err(|e| e.to_string())?.into_owned();
        let top = path.strip_prefix(".").unwrap_or(&path);
        if top == Path::new(entry) {
            io::copy(&mut item, out).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err(format!("{entry} fehlt im Archiv"))
}

#[cfg(unix)]
fn executable(p: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn executable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// At start: removes what an earlier update left, returns the footer line of an update that is
/// now running ("Aktualisiert auf 0.2.3"), and starts the daily checks in the background: the
/// program's and, with `content` (his link and the content folder), the course content's.
/// Silent on every failure.
pub fn at_start(home: &Path, exe: Option<&Path>, content: Option<(String, std::path::PathBuf)>) -> Option<String> {
    let memo_path = home.join("update.json");
    let mut memo = Memo::load(&memo_path);
    let news = memo.take_news(VERSION);
    if news.is_some() {
        memo.save(&memo_path);
    }
    let today = chrono::Local::now().date_naive();
    let due = due(memo.checked, today);
    if due {
        // Marked before asking: offline, pp asks again tomorrow, not at every start.
        memo.checked = Some(today);
        memo.save(&memo_path);
        if let Some((url, dest)) = content {
            crate::remote::check_in_background(url, dest);
        }
    }
    let exe = exe?;
    if opted_out(std::env::var_os(OPT_OUT).as_deref()) || foreign(exe, &|p| p.exists()) {
        return news;
    }
    let install = Install { dir: exe.parent()?.to_path_buf(), target: TARGET.to_string(), aside: cfg!(windows) };
    install.cleanup(&Disk);
    if due {
        std::thread::spawn(move || {
            if let Ok(Some(version)) = install.update(&Http::new(), &Disk, VERSION) {
                let mut memo = Memo::load(&memo_path);
                memo.updated_to = Some(version);
                memo.save(&memo_path);
            }
        });
    }
    news
}
