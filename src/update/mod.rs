//! Auto-update from the GitHub releases of `Kian738/pp-trainer`. At start, at most once a day and
//! in the background, pp asks for the latest release; when it is newer, the archive for this
//! target is downloaded, unpacked and put in place of the running binary (and of `pp-import`
//! when it sits next to pp). The next start says once "Aktualisiert auf x.y.z" in the footer.
//!
//! This file is the pure part: versions, asset names, the daily gate, which installs are left
//! alone. `apply` does the work behind the `Net` and `Files` traits, `real` implements them.

pub mod apply;
pub mod real;
#[cfg(test)]
mod tests;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::path::Path;

/// The latest published release (drafts and pre-releases are never "latest").
pub const LATEST: &str = "https://api.github.com/repos/Kian738/pp-trainer/releases/latest";

/// The version of this binary.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The target triple this binary was built for (set by `build.rs`).
pub const TARGET: &str = env!("PP_TARGET");

/// Opt-out: set to anything non-empty and pp never asks.
pub const OPT_OUT: &str = "PP_NO_UPDATE";

/// `"v0.2.10"` or `"0.2.10"` → `(0, 2, 10)`. Anything else (a pre-release suffix, a fourth
/// part) is not a version pp updates to.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().strip_prefix('v').unwrap_or(s.trim());
    let mut parts = s.split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// True when the release `tag` is newer than `current`.
pub fn newer(tag: &str, current: &str) -> bool {
    match (parse_version(tag), parse_version(current)) {
        (Some(t), Some(c)) => t > c,
        _ => false,
    }
}

/// `"v0.2.3"` → `"0.2.3"`.
pub fn bare(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

/// The archive extension the release workflow uses for a target.
pub fn archive_ext(target: &str) -> &'static str {
    if target.contains("windows") { "zip" } else { "tar.gz" }
}

/// The release asset with `program` (`pp` or `pp-import`) for `target`.
pub fn asset_name(program: &str, target: &str) -> String {
    format!("{program}-{target}.{}", archive_ext(target))
}

/// A program's file name on `target`, as it sits in the archive and next to pp.
pub fn exe_file(program: &str, target: &str) -> String {
    if target.contains("windows") { format!("{program}.exe") } else { program.to_string() }
}

/// The daily gate: true when no check happened today.
pub fn due(last: Option<NaiveDate>, today: NaiveDate) -> bool {
    last != Some(today)
}

/// Installs pp leaves alone: a dev build (inside a cargo target folder) and `cargo install`
/// (in a cargo `bin`). `marker` says whether a file exists; cargo leaves `CACHEDIR.TAG` in every
/// target folder and `.crates.toml` in its home.
pub fn foreign(exe: &Path, marker: &dyn Fn(&Path) -> bool) -> bool {
    let named = |p: &Path, n: &str| p.file_name() == Some(OsStr::new(n));
    // Up to three folders above the exe: target/<profile> or target/<triple>/<profile>.
    let in_target = exe.ancestors().skip(1).take(3).any(|d| named(d, "target") || marker(&d.join("CACHEDIR.TAG")));
    let in_cargo_bin = exe.parent().is_some_and(|bin| {
        named(bin, "bin") && bin.parent().is_some_and(|home| named(home, ".cargo") || marker(&home.join(".crates.toml")) || marker(&home.join(".crates2.json")))
    });
    in_target || in_cargo_bin
}

/// The opt-out variable, set and not empty.
pub fn opted_out(value: Option<&OsStr>) -> bool {
    value.is_some_and(|v| !v.is_empty())
}

/// What pp remembers between starts (`<home>/update.json`, apart from `state.json` so the
/// background thread never races the app's saves).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memo {
    /// The day of the last check.
    #[serde(default)]
    pub checked: Option<NaiveDate>,
    /// Set when an update was put in place; the next start shows it once and clears it.
    #[serde(default)]
    pub updated_to: Option<String>,
}

impl Memo {
    pub fn load(path: &Path) -> Memo {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = std::fs::write(path, text);
        }
    }

    /// The footer line for this start, once: only when the binary now running is the version
    /// that was put in place. The mark is cleared either way.
    pub fn take_news(&mut self, current: &str) -> Option<String> {
        let to = self.updated_to.take()?;
        (parse_version(&to).is_some() && parse_version(&to) == parse_version(current)).then(|| format!("Aktualisiert auf {}", bare(&to)))
    }
}

/// The part of the release answer pp reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

impl Release {
    pub fn parse(json: &str) -> Option<Release> {
        serde_json::from_str(json).ok()
    }

    /// The download address of the asset called `name`.
    pub fn url(&self, name: &str) -> Option<&str> {
        self.assets.iter().find(|a| a.name == name).map(|a| a.browser_download_url.as_str())
    }
}
