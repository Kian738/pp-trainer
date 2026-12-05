//! Compile and run one `.c` file. The process work sits behind [`Toolchain`].

use crate::diag::{self, Diag, Kind};
use std::hash::{Hash, Hasher};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Same flags as the course's `.vscode/run-c.ps1`.
pub const GCC_FLAGS: [&str; 6] = ["-std=c2x", "-Wall", "-Wextra", "-Wpedantic", "-g", "-O0"];
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// Output beyond this is cut (a runaway loop of printf).
const MAX_OUTPUT: usize = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Compiled {
    pub ok: bool,
    pub stderr: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ran {
    pub stdout: String,
    pub stderr: String,
    /// `None` when it was stopped after [`TIMEOUT`].
    pub code: Option<i32>,
    pub millis: u128,
}

pub trait Toolchain: Send + Sync {
    fn compile(&self, src: &Path, exe: &Path) -> io::Result<Compiled>;
    fn run(&self, exe: &Path, cwd: &Path) -> io::Result<Ran>;
}

/// Everything the trainer shows about one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub diags: Vec<Diag>,
    /// gcc's stderr when it failed without a parsable diagnostic (linker errors).
    pub raw_error: Option<String>,
    pub run: Option<Ran>,
    /// gcc missing or the process could not start.
    pub problem: Option<String>,
}

impl Outcome {
    pub fn compiled(&self) -> bool {
        self.problem.is_none() && self.raw_error.is_none() && !self.diags.iter().any(|d| d.kind == Kind::Error)
    }
}

/// Compiles `src` into `build_dir` (never into the course repo) and runs it in its folder.
pub fn execute(tc: &dyn Toolchain, src: &Path, build_dir: &Path) -> Outcome {
    let src = &plain(src);
    let exe = plain(build_dir).join(exe_name(src));
    let compiled = match tc.compile(src, &exe) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Outcome { problem: Some("gcc nicht gefunden (PATH)".into()), ..Outcome::default() };
        }
        Err(e) => return Outcome { problem: Some(format!("gcc: {e}")), ..Outcome::default() },
    };
    let diags = diag::parse(&compiled.stderr);
    if !compiled.ok {
        let raw_error = (!diags.iter().any(|d| d.kind == Kind::Error)).then(|| compiled.stderr.trim().to_string());
        return Outcome { diags, raw_error, ..Outcome::default() };
    }
    let cwd = src.parent().unwrap_or(Path::new("."));
    match tc.run(&exe, cwd) {
        Ok(run) => Outcome { diags, run: Some(run), ..Outcome::default() },
        Err(e) => Outcome { diags, problem: Some(format!("Start fehlgeschlagen: {e}")), ..Outcome::default() },
    }
}

/// `\\?\F:\x` → `F:\x`. `fs::canonicalize` returns such verbatim paths on Windows and
/// gcc's `cc1` cannot open them ("No such file or directory").
pub fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// `p.c` in `04.06i_integer_promotion` → `0406i_integer_promotion-p-<hash>.exe`.
fn exe_name(src: &Path) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    src.hash(&mut h);
    let part = |p: Option<&std::ffi::OsStr>| {
        p.map(|s| s.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect::<String>())
            .unwrap_or_default()
    };
    let dir = part(src.parent().and_then(Path::file_name));
    format!("{dir}-{}-{:08x}.exe", part(src.file_stem()), h.finish() as u32)
}

/// The real gcc on PATH.
pub struct Gcc;

impl Toolchain for Gcc {
    fn compile(&self, src: &Path, exe: &Path) -> io::Result<Compiled> {
        if let Some(dir) = exe.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let out = Command::new("gcc")
            .args(GCC_FLAGS)
            .arg("-fdiagnostics-color=never")
            .arg(src)
            .arg("-o")
            .arg(exe)
            .current_dir(src.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .output()?;
        Ok(Compiled { ok: out.status.success(), stderr: text(&out.stderr) })
    }

    fn run(&self, exe: &Path, cwd: &Path) -> io::Result<Ran> {
        use wait_timeout::ChildExt;
        let start = Instant::now();
        let mut child = Command::new(exe)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Read both pipes on threads so a chatty program cannot block on a full pipe.
        let out = drain(child.stdout.take());
        let err = drain(child.stderr.take());
        let code = match child.wait_timeout(TIMEOUT)? {
            Some(status) => status.code(),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                None
            }
        };
        let millis = start.elapsed().as_millis();
        Ok(Ran { stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default(), code, millis })
    }
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = pipe {
            let _ = p.take(MAX_OUTPUT as u64).read_to_end(&mut buf);
        }
        text(&buf)
    })
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// Where builds go: `<home>/build`.
pub fn build_dir(home: &Path) -> PathBuf {
    home.join("build")
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::sync::Mutex;

    /// Returns canned results and records what it was asked to do.
    #[derive(Default)]
    pub struct FakeToolchain {
        pub compile: Mutex<Option<io::Result<Compiled>>>,
        pub run: Mutex<Option<io::Result<Ran>>>,
        pub calls: Mutex<Vec<String>>,
    }

    impl Toolchain for FakeToolchain {
        fn compile(&self, src: &Path, exe: &Path) -> io::Result<Compiled> {
            self.calls.lock().unwrap().push(format!("compile {} -> {}", src.display(), exe.display()));
            self.compile.lock().unwrap().take().unwrap_or(Ok(Compiled { ok: true, stderr: String::new() }))
        }
        fn run(&self, exe: &Path, cwd: &Path) -> io::Result<Ran> {
            self.calls.lock().unwrap().push(format!("run {} in {}", exe.display(), cwd.display()));
            self.run.lock().unwrap().take().unwrap_or(Ok(Ran::default()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeToolchain;
    use super::*;

    fn src() -> PathBuf {
        PathBuf::from("/pp/04.06i_integer_promotion/p.c")
    }

    #[test]
    fn builds_outside_the_repo_and_runs_in_the_folder() {
        let tc = FakeToolchain::default();
        *tc.run.lock().unwrap() = Some(Ok(Ran { stdout: "a: 127\n".into(), code: Some(0), ..Ran::default() }));
        let o = execute(&tc, &src(), Path::new("/home/build"));
        assert!(o.compiled());
        assert_eq!(o.run.unwrap().stdout, "a: 127\n");
        let calls = tc.calls.lock().unwrap();
        assert!(calls[0].contains("0406i_integer_promotion-p-"), "{}", calls[0]);
        assert!(calls[0].replace('\\', "/").contains("/home/build/"));
        assert!(calls[1].replace('\\', "/").ends_with("in /pp/04.06i_integer_promotion"));
    }

    #[test]
    fn compile_error_does_not_run() {
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() =
            Some(Ok(Compiled { ok: false, stderr: "p.c:8:9: error: 'a' undeclared\n".into() }));
        let o = execute(&tc, &src(), Path::new("/b"));
        assert!(!o.compiled());
        assert_eq!(o.diags.len(), 1);
        assert_eq!(o.raw_error, None);
        assert_eq!(tc.calls.lock().unwrap().len(), 1);
    }

    #[test]
    fn linker_error_keeps_raw_text() {
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() =
            Some(Ok(Compiled { ok: false, stderr: "undefined reference to `WinMain'\ncollect2.exe: error: ld returned 1\n".into() }));
        let o = execute(&tc, &src(), Path::new("/b"));
        assert!(o.raw_error.unwrap().contains("WinMain"));
    }

    #[test]
    fn missing_gcc_is_named() {
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() = Some(Err(io::Error::from(io::ErrorKind::NotFound)));
        assert_eq!(execute(&tc, &src(), Path::new("/b")).problem.as_deref(), Some("gcc nicht gefunden (PATH)"));
    }

    /// Regression: the real run failed on every example with `\\?\F:…: No such file`.
    #[test]
    fn verbatim_paths_become_plain_for_gcc() {
        assert_eq!(plain(Path::new(r"\\?\F:\pp\04.05a_main\p.c")), PathBuf::from(r"F:\pp\04.05a_main\p.c"));
        assert_eq!(plain(Path::new(r"F:\pp\p.c")), PathBuf::from(r"F:\pp\p.c"));
        let tc = FakeToolchain::default();
        execute(&tc, Path::new(r"\\?\F:\pp\04.05a_main\p.c"), Path::new(r"\\?\C:\h\build"));
        let calls = tc.calls.lock().unwrap();
        assert!(!calls[0].contains(r"\\?\"), "{}", calls[0]);
    }

    #[test]
    fn exe_names_are_distinct_per_file() {
        assert_ne!(exe_name(Path::new("/a/x/p1.c")), exe_name(Path::new("/a/x/p2.c")));
        assert_eq!(exe_name(Path::new("/a/05.06m_ß/p.c")).split('-').next(), Some("0506m_"));
    }
}
