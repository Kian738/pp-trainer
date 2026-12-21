//! The real toolchain: compiler and program processes.

use super::{compiler, utf8, Cancel, Compiled, Ran, Toolchain, COMPILE_TIMEOUT, GCC_FLAGS, TIMEOUT};
use std::io::{self, Read};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Output beyond this is cut (a runaway loop of printf).
const MAX_OUTPUT: usize = 64 * 1024;
/// How often a running program is checked for [`Cancel`].
const POLL: Duration = Duration::from_millis(40);

/// The compiler: `PP_CC`, else `clang` if it runs, else `gcc` (see [`compiler`]).
pub struct Gcc {
    pub cc: String,
    /// `gcc 13`, asked from the compiler once and only when a build fails.
    label: std::sync::OnceLock<Option<String>>,
}

impl Gcc {
    pub fn from_env() -> Self {
        Gcc::new(compiler::default_name())
    }

    pub fn new(cc: impl Into<String>) -> Self {
        Gcc { cc: cc.into(), label: std::sync::OnceLock::new() }
    }
}

/// A child's exit status as one number. A signal is reported like Cygwin does (`sig << 8`),
/// so the same crash reads the same on every system.
fn status_code(status: ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(sig) = status.signal() {
            return Some(sig << 8);
        }
    }
    status.code()
}

impl Toolchain for Gcc {
    fn label(&self) -> Option<String> {
        self.label.get_or_init(|| compiler::label(&self.cc)).clone()
    }

    fn compile(&self, src: &Path, helper: &Path, exe: &Path) -> io::Result<Compiled> {
        use wait_timeout::ChildExt;
        if let Some(dir) = exe.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Windows + MinGW: a manifest makes argv UTF-8 (see `utf8`); any failure builds without it.
        let manifest = utf8::windres_for(&self.cc).and_then(|w| utf8::manifest_object(&w, exe.parent().unwrap_or(Path::new("."))));
        let mut child = Command::new(&self.cc)
            .args(GCC_FLAGS)
            .arg("-fdiagnostics-color=never")
            .arg(src)
            .arg(helper)
            .args(&manifest)
            .arg("-o")
            .arg(exe)
            .current_dir(src.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let err = drain(child.stderr.take());
        match child.wait_timeout(COMPILE_TIMEOUT)? {
            Some(status) => Ok(Compiled { ok: status.success(), stderr: err.join().unwrap_or_default().0 }),
            None => {
                let _ = child.kill();
                let _ = child.wait();
                Err(io::Error::from(io::ErrorKind::TimedOut))
            }
        }
    }

    fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, args: &[String], cancel: Cancel) -> io::Result<Ran> {
        use wait_timeout::ChildExt;
        let start = Instant::now();
        let mut child = Command::new(exe)
            .args(args)
            .current_dir(cwd)
            .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        // Written on a thread (a program that never reads must not block us); the pipe closes
        // when the thread ends, which is the program's end of input.
        if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
            let text = text.to_string();
            std::thread::spawn(move || {
                use std::io::Write;
                let _ = pipe.write_all(text.as_bytes());
            });
        }
        // Read both pipes on threads so a chatty program cannot block on a full pipe.
        let out = drain(child.stdout.take());
        let err = drain(child.stderr.take());
        let code = loop {
            if let Some(status) = child.wait_timeout(POLL)? {
                break status_code(status);
            }
            if start.elapsed() >= TIMEOUT || cancel() {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        };
        let millis = start.elapsed().as_millis();
        let (stdout, omitted) = out.join().unwrap_or_default();
        Ok(Ran { stdout, stderr: err.join().unwrap_or_default().0, code, millis, omitted })
    }
}

/// Reads a pipe to its end. Keeps the first [`MAX_OUTPUT`] bytes and counts the lines after
/// them, so the screen can say how much was left out.
fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<(String, usize)> {
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut omitted = 0;
        if let Some(mut p) = pipe {
            let mut buf = [0u8; 8192];
            while let Ok(n) = p.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let room = MAX_OUTPUT.saturating_sub(kept.len()).min(n);
                kept.extend_from_slice(&buf[..room]);
                omitted += buf[room..n].iter().filter(|&&b| b == b'\n').count();
            }
        }
        (text(&kept), omitted)
    })
}

fn text(bytes: &[u8]) -> String {
    utf8::decode(bytes).replace("\r\n", "\n")
}

