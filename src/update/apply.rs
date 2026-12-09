//! The update itself, behind `Net` and `Files`: ask for the latest release, download the archives
//! into a staging folder next to pp, unpack, and put the new binaries in place. Nothing is
//! replaced until every download and unpack has worked.

use super::{Release, asset_name, bare, exe_file, newer};
use std::io;
use std::path::{Path, PathBuf};

/// The network: the release answer and downloads.
pub trait Net {
    /// The latest release as JSON. Gives up fast when offline.
    fn latest(&self) -> Result<String, String>;
    /// Downloads `url` into the file `to`.
    fn download(&self, url: &str, to: &Path) -> Result<(), String>;
}

/// The file system next to pp.
pub trait Files {
    fn exists(&self, p: &Path) -> bool;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    /// Removes a file or a whole folder.
    fn remove(&self, p: &Path) -> io::Result<()>;
    fn create_dir(&self, p: &Path) -> io::Result<()>;
    /// Writes the archive member `entry` to `dest` and makes it executable.
    fn unpack(&self, archive: &Path, entry: &str, dest: &Path) -> Result<(), String>;
}

/// Where pp is installed and how a binary is replaced there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    /// The folder of the running pp.
    pub dir: PathBuf,
    pub target: String,
    /// Windows: a running exe cannot be overwritten, only renamed, so the old one is moved aside
    /// (`pp.exe.old`) and removed on the next start. Elsewhere the new file is renamed over it.
    pub aside: bool,
}

/// The programs an update replaces; `pp-import` first, so a failure there leaves pp as it was.
const PROGRAMS: [&str; 2] = ["pp-import", "pp"];

/// The renamed-aside old binary: `pp.exe` → `pp.exe.old`.
pub fn old(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".old");
    PathBuf::from(s)
}

/// The staging folder for downloads, next to pp (same drive, so the final rename works).
pub fn staging(dir: &Path) -> PathBuf {
    dir.join(".pp-update")
}

impl Install {
    fn path(&self, program: &str) -> PathBuf {
        self.dir.join(exe_file(program, &self.target))
    }

    /// Leftovers of an earlier run: binaries moved aside, an unfinished download. Errors are
    /// ignored (another pp may still run the old exe; the next start tries again).
    pub fn cleanup(&self, files: &dyn Files) {
        for program in PROGRAMS {
            let o = old(&self.path(program));
            if files.exists(&o) {
                let _ = files.remove(&o);
            }
        }
        let stage = staging(&self.dir);
        if files.exists(&stage) {
            let _ = files.remove(&stage);
        }
    }

    /// One update: `Ok(Some(version))` when new binaries are in place, `Ok(None)` when there is
    /// nothing newer (or no archive for this target), `Err` when something failed on the way.
    pub fn update(&self, net: &dyn Net, files: &dyn Files, current: &str) -> Result<Option<String>, String> {
        let release = Release::parse(&net.latest()?).ok_or("Antwort von GitHub nicht lesbar")?;
        if !newer(&release.tag_name, current) {
            return Ok(None);
        }
        if release.url(&asset_name("pp", &self.target)).is_none() {
            return Ok(None);
        }
        let stage = staging(&self.dir);
        if files.exists(&stage) {
            let _ = files.remove(&stage);
        }
        files.create_dir(&stage).map_err(|e| e.to_string())?;
        let result = self.fetch_and_swap(&release, net, files, &stage);
        let _ = files.remove(&stage);
        result.map(|()| Some(bare(&release.tag_name).to_string()))
    }

    fn fetch_and_swap(&self, release: &Release, net: &dyn Net, files: &dyn Files, stage: &Path) -> Result<(), String> {
        let mut ready = Vec::new();
        for program in PROGRAMS {
            let dest = self.path(program);
            // pp-import only where he has it next to pp; on targets without it, pp alone.
            if program != "pp" && !files.exists(&dest) {
                continue;
            }
            let name = asset_name(program, &self.target);
            let Some(url) = release.url(&name) else { continue };
            let archive = stage.join(&name);
            net.download(url, &archive)?;
            let entry = exe_file(program, &self.target);
            let new = stage.join(&entry);
            files.unpack(&archive, &entry, &new)?;
            ready.push((new, dest));
        }
        for (new, dest) in &ready {
            self.swap(files, new, dest)?;
        }
        Ok(())
    }

    fn swap(&self, files: &dyn Files, new: &Path, dest: &Path) -> Result<(), String> {
        if !self.aside {
            return files.rename(new, dest).map_err(|e| e.to_string());
        }
        let aside = old(dest);
        if files.exists(&aside) {
            files.remove(&aside).map_err(|e| e.to_string())?;
        }
        files.rename(dest, &aside).map_err(|e| e.to_string())?;
        if let Err(e) = files.rename(new, dest) {
            // Put the old one back: a missing pp is worse than an old one.
            let _ = files.rename(&aside, dest);
            return Err(e.to_string());
        }
        Ok(())
    }
}
