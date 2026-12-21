use super::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::TcpListener;

const SECRET: &str = "https://gist.githubusercontent.com/kian/0123abcd/raw/content.zip?token=s3cret";

fn zip_bytes(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, body) in entries {
        w.start_file(*name, opts).unwrap();
        w.write_all(body.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}

fn tmp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pp-remote-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(staging(&d.join("content")));
    fs::create_dir_all(&d).unwrap();
    d
}

/// The network in a test: answers with a fixed result and records the ETag it was asked with.
struct Fake {
    answer: Result<(Vec<u8>, Option<&'static str>), Failure>,
    asked: RefCell<Vec<Option<String>>>,
}

impl Fake {
    fn serving(zip: Vec<u8>, etag: Option<&'static str>) -> Fake {
        Fake { answer: Ok((zip, etag)), asked: RefCell::new(Vec::new()) }
    }
}

impl Link for Fake {
    fn fetch(&self, _url: &str, etag: Option<&str>, to: &Path) -> Result<Got, Failure> {
        self.asked.borrow_mut().push(etag.map(str::to_string));
        let (zip, tag) = self.answer.clone()?;
        if etag.is_some() && etag == tag {
            return Ok(Got::Unchanged);
        }
        fs::write(to, zip).unwrap();
        Ok(Got::Fresh { etag: tag.map(str::to_string) })
    }
}

#[test]
fn links_are_told_from_paths() {
    assert!(is_link(SECRET));
    assert!(is_link("  \"https://example.org/c.zip\"  "), "pasted with quotes and spaces");
    assert!(is_link("http://127.0.0.1:8080/c.zip"), "a local test server");
    assert!(!is_link("http://example.org/c.zip"), "plain http only to this machine");
    assert!(!is_link("C:\\Users\\kian\\Skript"));
    assert!(!is_link("https://"));
    assert!(!is_link("https://a b"));
    assert_eq!(clean(" 'https://x.org/a' "), "https://x.org/a");
}

#[test]
fn only_the_host_is_ever_shown() {
    assert_eq!(host(SECRET), "gist.githubusercontent.com");
    assert_eq!(host("https://user:pw@example.org:8443/x"), "example.org:8443");
    assert_eq!(host("nonsense"), "nonsense");
    assert_eq!(host("https:///x"), "Link");
    for f in [Failure::Status(404), Failure::Status(403), Failure::Status(500), Failure::Timeout, Failure::Unreachable, Failure::TooBig, Failure::Other] {
        let line = describe(SECRET, f);
        assert!(line.starts_with("gist.githubusercontent.com"), "{line}");
        assert!(!line.contains("s3cret") && !line.contains("0123abcd") && !line.contains("kian"), "{line}");
    }
}

#[test]
fn a_fresh_zip_is_installed_and_its_etag_kept() {
    let d = tmp("fresh").join("content");
    let fake = Fake::serving(zip_bytes(&[("content/04.05a_main.json", "{}"), ("content/04.05a_main-1.png", "png")]), Some("\"v1\""));
    assert_eq!(refresh(&fake, SECRET, &d), Ok(Some(1)));
    assert_eq!(fs::read_to_string(d.join("04.05a_main.json")).unwrap(), "{}");
    assert!(d.join("04.05a_main-1.png").exists());
    assert_eq!(fs::read_to_string(d.join(ETAG)).unwrap(), "\"v1\"");
    assert!(!staging(&d).exists(), "the staging folder is gone");

    // The next day: asked with the ETag, unchanged, nothing touched.
    fs::write(d.join("04.05a_main.json"), "mine").unwrap();
    assert_eq!(refresh(&fake, SECRET, &d), Ok(None));
    assert_eq!(fake.asked.borrow().as_slice(), [None, Some("\"v1\"".to_string())]);
    assert_eq!(fs::read_to_string(d.join("04.05a_main.json")).unwrap(), "mine");
}

#[test]
fn a_zip_with_dotdot_is_refused_whole() {
    let d = tmp("dotdot").join("content");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a.json"), "old").unwrap();
    let fake = Fake::serving(zip_bytes(&[("a.json", "new"), ("../evil.json", "x")]), None);
    let err = refresh(&fake, SECRET, &d).unwrap_err();
    assert!(err.contains(".."), "{err}");
    assert_eq!(fs::read_to_string(d.join("a.json")).unwrap(), "old", "nothing moved");
    assert!(!d.parent().unwrap().join("evil.json").exists());
    assert!(!staging(&d).exists());
}

#[test]
fn a_failed_download_leaves_the_content_and_names_only_the_host() {
    let d = tmp("fail").join("content");
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("a.json"), "old").unwrap();
    let fake = Fake { answer: Err(Failure::Status(404)), asked: RefCell::new(Vec::new()) };
    let err = refresh(&fake, SECRET, &d).unwrap_err();
    assert_eq!(err, "gist.githubusercontent.com: nicht gefunden (404), Link prüfen");
    assert_eq!(fs::read_to_string(d.join("a.json")).unwrap(), "old");

    let garbage = Fake::serving(b"<html>sign in</html>".to_vec(), None);
    assert_eq!(refresh(&garbage, SECRET, &d).unwrap_err(), "Download ist kein lesbares Zip");
}

#[test]
fn news_is_told_once() {
    let d = tmp("news");
    assert_eq!(take_news(&d), None);
    fs::write(d.join(NEWS), "").unwrap();
    assert_eq!(take_news(&d), Some("Skript aktualisiert"));
    assert_eq!(take_news(&d), None);
}

#[test]
fn the_download_is_capped() {
    let d = tmp("cap");
    assert_eq!(save_capped(&b"12345"[..], &d.join("a"), 5), Ok(()));
    assert_eq!(save_capped(&b"123456"[..], &d.join("b"), 5), Err(Failure::TooBig));
}

/// A tiny HTTP server on 127.0.0.1: `/start` redirects to `/zip`, which answers 304 when asked
/// with its ETag; anything else is 404. Serves `rounds` requests.
fn serve(zip: Vec<u8>, rounds: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let handle = std::thread::spawn(move || {
        let mut seen = Vec::new();
        for stream in listener.incoming().take(rounds) {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut first = String::new();
            reader.read_line(&mut first).unwrap();
            let mut tag = None;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = line.split_once(':')
                    && k.eq_ignore_ascii_case("if-none-match")
                {
                    tag = Some(v.trim().to_string());
                }
            }
            let path = first.split_whitespace().nth(1).unwrap_or("").to_string();
            seen.push(format!("{path} {}", tag.as_deref().unwrap_or("-")));
            let head = |status: &str, extra: &str, len: usize| format!("HTTP/1.1 {status}\r\n{extra}Content-Length: {len}\r\nConnection: close\r\n\r\n");
            match path.as_str() {
                "/start?k=s3cret" => stream.write_all(head("302 Found", "Location: /zip\r\n", 0).as_bytes()).unwrap(),
                "/zip" if tag.as_deref() == Some("\"v1\"") => stream.write_all(head("304 Not Modified", "ETag: \"v1\"\r\n", 0).as_bytes()).unwrap(),
                "/zip" => {
                    stream.write_all(head("200 OK", "ETag: \"v1\"\r\nContent-Type: application/zip\r\n", zip.len()).as_bytes()).unwrap();
                    stream.write_all(&zip).unwrap();
                }
                _ => stream.write_all(head("404 Not Found", "", 0).as_bytes()).unwrap(),
            }
        }
        seen
    });
    (base, handle)
}

#[test]
fn the_real_client_follows_redirects_and_asks_with_the_etag() {
    let d = tmp("http").join("content");
    let (base, server) = serve(zip_bytes(&[("04.05a_main.json", "{\"a\":1}")]), 5);
    let link = HttpLink::new();
    let url = format!("{base}/start?k=s3cret");
    assert_eq!(refresh(&link, &url, &d), Ok(Some(1)));
    assert_eq!(fs::read_to_string(d.join("04.05a_main.json")).unwrap(), "{\"a\":1}");
    assert_eq!(fs::read_to_string(d.join(ETAG)).unwrap(), "\"v1\"");
    assert_eq!(refresh(&link, &url, &d), Ok(None), "unchanged: 304");
    let err = refresh(&link, &format!("{base}/gone?k=s3cret"), &d).unwrap_err();
    assert_eq!(err, format!("{}: nicht gefunden (404), Link prüfen", host(&base)));
    assert!(!err.contains("s3cret"));
    let seen = server.join().unwrap();
    assert_eq!(seen, ["/start?k=s3cret -", "/zip -", "/start?k=s3cret \"v1\"", "/zip \"v1\"", "/gone?k=s3cret \"v1\""]);
}
