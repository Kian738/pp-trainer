//! Compile and run one `.c` file. The process work sits behind [`Toolchain`].

use crate::build;
pub mod compiler;
use crate::diag::{self, Diag, Kind};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

/// Same flags as the course's `.vscode/run-c.ps1`.
pub const GCC_FLAGS: [&str; 6] = ["-std=c2x", "-Wall", "-Wextra", "-Wpedantic", "-g", "-O0"];
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// A compiler that takes longer than this is killed.
pub const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);
/// Shown when the compiler is missing.
pub const NO_COMPILER: &str = "Kein Compiler gefunden – clang oder gcc installieren oder PP_CC setzen";
pub const COMPILE_TIMED_OUT: &str = "Kompilieren abgebrochen (30 s)";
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
    /// `None` when it was stopped after [`TIMEOUT`]. A signal is `sig << 8`, as Cygwin does.
    pub code: Option<i32>,
    pub millis: u128,
    /// Lines of output that were read but not kept (see [`MAX_OUTPUT`]).
    pub omitted: usize,
}

/// Linked into every program: stdout is unbuffered, so a program that crashes after a printf
/// still shows that output, as it does in a terminal (a pipe is full-buffered and the buffer
/// is lost on SIGSEGV).
pub const HELPER_SRC: &str = "#include <stdio.h>
__attribute__((constructor)) static void pp_unbuffered(void) { setvbuf(stdout, NULL, _IONBF, 0); }
";
/// File name of the helper in the build folder.
pub const HELPER_NAME: &str = "pp_unbuffered.c";

/// Asked while a program runs: true means stop it now.
pub type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

/// How often a running program is checked for [`Cancel`].
const POLL: Duration = Duration::from_millis(40);

pub trait Toolchain: Send + Sync {
    /// `helper` is the translation unit with [`HELPER_SRC`], compiled together with `src`.
    fn compile(&self, src: &Path, helper: &Path, exe: &Path) -> io::Result<Compiled>;
    /// Name and major version of the compiler (`gcc 13`), for messages. `None` when unknown.
    fn label(&self) -> Option<String> {
        None
    }
    /// `stdin` is what the program reads (closed after it); `None` gives it an empty input.
    /// `cancel` turns true when a newer run is waiting: the program is stopped at once.
    fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, cancel: Cancel) -> io::Result<Ran>;
}

/// Everything the trainer shows about one run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outcome {
    pub diags: Vec<Diag>,
    /// gcc's stderr when it failed without a parsable diagnostic (linker errors).
    pub raw_error: Option<String>,
    /// A plain-German reason when the build failed for lack of `main` (see [`diag::missing_main`]).
    pub explained: Option<String>,
    /// One line above the errors: the compiler is too old for the C23 the script uses.
    pub hint: Option<String>,
    pub run: Option<Ran>,
    /// gcc missing or the process could not start.
    pub problem: Option<String>,
}

impl Outcome {
    /// gcc warned that a value is used before it was set: what the program printed is not
    /// reproducible, so a mismatch is no mistake.
    pub fn uninitialized(&self) -> bool {
        self.compiled()
            && self.run.is_some()
            && self.diags.iter().any(|d| d.kind == Kind::Warning && matches!(d.flag.as_deref(), Some("-Wuninitialized" | "-Wmaybe-uninitialized")))
    }

    pub fn compiled(&self) -> bool {
        self.problem.is_none() && self.raw_error.is_none() && !self.diags.iter().any(|d| d.kind == Kind::Error)
    }
}

/// Compiles `src` into `build_dir` (never into the course repo) and runs it in its folder.
pub fn execute(tc: &dyn Toolchain, src: &Path, build_dir: &Path) -> Outcome {
    execute_cancellable(tc, src, build_dir, &|| false)
}

/// [`execute`] that stops the program as soon as `cancel` says so.
pub fn execute_cancellable(tc: &dyn Toolchain, src: &Path, build_dir: &Path, cancel: Cancel) -> Outcome {
    execute_with_input(tc, src, build_dir, None, cancel)
}

/// [`execute_cancellable`] with `stdin` as the program's input.
pub fn execute_with_input(tc: &dyn Toolchain, src: &Path, build_dir: &Path, stdin: Option<&str>, cancel: Cancel) -> Outcome {
    let src = &plain(src);
    // An unchanged file is not compiled again (see `build`).
    let (compiled, exe) = match build::ensure(tc, src, &plain(build_dir)) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Outcome { problem: Some(NO_COMPILER.into()), ..Outcome::default() };
        }
        Err(e) if e.kind() == io::ErrorKind::TimedOut => {
            return Outcome { problem: Some(COMPILE_TIMED_OUT.into()), ..Outcome::default() };
        }
        Err(e) => return Outcome { problem: Some(format!("gcc: {e}")), ..Outcome::default() },
    };
    let diags = diag::parse(&compiled.stderr);
    if !compiled.ok {
        let raw_error = (!diags.iter().any(|d| d.kind == Kind::Error)).then(|| compiled.stderr.trim().to_string());
        let file = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "p.c".into());
        let source = std::fs::read_to_string(src).unwrap_or_default();
        let explained = diag::missing_main(&source, &file, &compiled.stderr).filter(|_| !diags.iter().any(|d| d.kind == Kind::Error) || source.trim().is_empty());
        let hint = compiler::c23_hint(&compiled.stderr, tc.label().as_deref());
        return Outcome { diags, raw_error, explained, hint, ..Outcome::default() };
    }
    let cwd = src.parent().unwrap_or(Path::new("."));
    match tc.run(&exe, cwd, stdin, cancel) {
        Ok(run) => Outcome { diags, run: Some(run), ..Outcome::default() },
        Err(e) => Outcome { diags, problem: Some(format!("Start fehlgeschlagen: {e}")), ..Outcome::default() },
    }
}

/// `\\?\F:\x` → `F:\x`. `fs::canonicalize` returns such verbatim paths on Windows and
/// gcc's `cc1` cannot open them ("No such file or directory"). Other systems have none.
#[cfg(windows)]
pub fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

#[cfg(not(windows))]
pub fn plain(p: &Path) -> PathBuf {
    p.to_path_buf()
}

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
        let mut child = Command::new(&self.cc)
            .args(GCC_FLAGS)
            .arg("-fdiagnostics-color=never")
            .arg(src)
            .arg(helper)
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

    fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, cancel: Cancel) -> io::Result<Ran> {
        use wait_timeout::ChildExt;
        let start = Instant::now();
        let mut child = Command::new(exe)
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
        /// The input of the last run.
        pub stdin: Mutex<Option<String>>,
        /// Leaves a file at the exe path like a real gcc (the cache checks for it).
        pub write_exe: bool,
    }

    impl Toolchain for FakeToolchain {
        fn compile(&self, src: &Path, helper: &Path, exe: &Path) -> io::Result<Compiled> {
            self.calls.lock().unwrap().push(format!("compile {} + {} -> {}", src.display(), helper.display(), exe.display()));
            if self.write_exe {
                std::fs::create_dir_all(exe.parent().unwrap())?;
                std::fs::write(exe, b"exe")?;
            }
            self.compile.lock().unwrap().take().unwrap_or(Ok(Compiled { ok: true, stderr: String::new() }))
        }
        fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, _cancel: Cancel) -> io::Result<Ran> {
            self.calls.lock().unwrap().push(format!("run {} in {}", exe.display(), cwd.display()));
            *self.stdin.lock().unwrap() = stdin.map(str::to_string);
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

    /// A build folder the test may create (a root path like `/b` is not writable on Linux).
    fn build_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pp-exec-build-{name}-{}", std::process::id()))
    }

    #[test]
    fn builds_outside_the_repo_and_runs_in_the_folder() {
        let tc = FakeToolchain::default();
        *tc.run.lock().unwrap() = Some(Ok(Ran { stdout: "a: 127\n".into(), code: Some(0), ..Ran::default() }));
        let build = build_dir("outside");
        let o = execute(&tc, &src(), &build);
        assert!(o.compiled());
        assert_eq!(o.run.unwrap().stdout, "a: 127\n");
        let calls = tc.calls.lock().unwrap();
        assert!(calls[0].contains("0406i_integer_promotion-p-"), "{}", calls[0]);
        assert!(calls[0].contains(&*build.to_string_lossy()), "{}", calls[0]);
        assert!(calls[1].replace('\\', "/").ends_with("in /pp/04.06i_integer_promotion"));
    }

    #[test]
    fn compile_error_does_not_run() {
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() =
            Some(Ok(Compiled { ok: false, stderr: "p.c:8:9: error: 'a' undeclared\n".into() }));
        let o = execute(&tc, &src(), &build_dir("error"));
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
        let o = execute(&tc, &src(), &build_dir("linker"));
        assert!(o.raw_error.unwrap().contains("WinMain"));
    }

    #[test]
    fn an_old_compiler_gets_a_hint_above_the_raw_errors() {
        struct Old(FakeToolchain);
        impl Toolchain for Old {
            fn compile(&self, s: &Path, h: &Path, e: &Path) -> io::Result<Compiled> {
                self.0.compile(s, h, e)
            }
            fn label(&self) -> Option<String> {
                Some("gcc 13".into())
            }
            fn run(&self, e: &Path, c: &Path, i: Option<&str>, x: Cancel) -> io::Result<Ran> {
                self.0.run(e, c, i, x)
            }
        }
        let tc = Old(FakeToolchain::default());
        let err = "bi.c:2:12: warning: implicit declaration of function '_BitInt' [-Wimplicit-function-declaration]
bi.c:2:19: error: expected ';' before 'b'
";
        *tc.0.compile.lock().unwrap() = Some(Ok(Compiled { ok: false, stderr: err.into() }));
        let o = execute(&tc, &src(), &build_dir("c23"));
        assert_eq!(o.hint.as_deref(), Some("Dein Compiler (gcc 13) kennt C23 `_BitInt` noch nicht · clang oder gcc ≥ 14 installieren"));
        assert_eq!(o.diags.len(), 2, "the raw errors stay");
        *tc.0.compile.lock().unwrap() = Some(Ok(Compiled { ok: false, stderr: "p.c:8:9: error: 'a' undeclared
".into() }));
        assert_eq!(execute(&tc, &src(), &build_dir("c23b")).hint, None);
    }

    #[test]
    fn missing_gcc_is_named() {
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() = Some(Err(io::Error::from(io::ErrorKind::NotFound)));
        assert_eq!(execute(&tc, &src(), &build_dir("nogcc")).problem.as_deref(), Some(NO_COMPILER));
    }

    /// Regression: the real run failed on every example with `\\?\F:…: No such file`.
    #[cfg(windows)]
    #[test]
    fn verbatim_paths_become_plain_for_gcc() {
        assert_eq!(plain(Path::new(r"\\?\F:\pp\04.05a_main\p.c")), PathBuf::from(r"F:\pp\04.05a_main\p.c"));
        assert_eq!(plain(Path::new(r"F:\pp\p.c")), PathBuf::from(r"F:\pp\p.c"));
        let tc = FakeToolchain::default();
        execute(&tc, Path::new(r"\\?\F:\pp\04.05a_main\p.c"), Path::new(r"\\?\C:\h\build"));
        let calls = tc.calls.lock().unwrap();
        assert!(!calls[0].contains(r"\\?\"), "{}", calls[0]);
    }

    /// A real folder with one source file, for the cache tests.
    fn site(name: &str, code: &str) -> (PathBuf, PathBuf) {
        let d = std::env::temp_dir().join(format!("pp-exec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("04.05a_x")).unwrap();
        std::fs::write(d.join("04.05a_x").join("p.c"), code).unwrap();
        (d.join("04.05a_x").join("p.c"), d.join("build"))
    }

    fn compiles(tc: &FakeToolchain) -> usize {
        tc.calls.lock().unwrap().iter().filter(|c| c.starts_with("compile")).count()
    }

    #[test]
    fn unchanged_source_is_compiled_once() {
        let (src, build) = site("once", "int main(void){return 0;}");
        let tc = FakeToolchain { write_exe: true, ..Default::default() };
        *tc.compile.lock().unwrap() = Some(Ok(Compiled { ok: true, stderr: "p.c:1:1: warning: w
".into() }));
        let first = execute(&tc, &src, &build);
        let second = execute(&tc, &src, &build);
        assert_eq!(compiles(&tc), 1);
        assert_eq!(tc.calls.lock().unwrap().iter().filter(|c| c.starts_with("run")).count(), 2);
        assert_eq!(first.diags, second.diags, "the warning survives the cache");
        assert_eq!(second.diags.len(), 1);
    }

    #[test]
    fn a_source_edit_compiles_again() {
        let (src, build) = site("edit", "int main(void){return 0;}");
        let tc = FakeToolchain { write_exe: true, ..Default::default() };
        execute(&tc, &src, &build);
        std::fs::write(&src, "int main(void){return 1;}").unwrap();
        execute(&tc, &src, &build);
        assert_eq!(compiles(&tc), 2);
        execute(&tc, &src, &build);
        assert_eq!(compiles(&tc), 2);
        let exes = std::fs::read_dir(&build).unwrap().flatten().filter(|e| e.path().extension().is_none_or(|x| x != "txt" && x != "c")).count();
        assert_eq!(exes, 2, "the old build is only a moment old: a run may still be about to start it");
    }

    #[test]
    fn a_failed_compile_is_cached_without_running() {
        let (src, build) = site("fail", "int main(void){x}");
        let tc = FakeToolchain::default();
        *tc.compile.lock().unwrap() = Some(Ok(Compiled { ok: false, stderr: "p.c:1:17: error: 'x' undeclared
".into() }));
        let a = execute(&tc, &src, &build);
        let b = execute(&tc, &src, &build);
        assert_eq!((compiles(&tc), a.diags.len(), b.diags.len()), (1, 1, 1));
        assert!(b.run.is_none());
    }

    #[test]
    fn a_deleted_exe_is_built_again() {
        let (src, build) = site("gone", "int main(void){return 0;}");
        let tc = FakeToolchain { write_exe: true, ..Default::default() };
        execute(&tc, &src, &build);
        for e in std::fs::read_dir(&build).unwrap().flatten() {
            if crate::build::is_exe(&e.path()) {
                std::fs::remove_file(e.path()).unwrap();
            }
        }
        execute(&tc, &src, &build);
        assert_eq!(compiles(&tc), 2);
    }

    #[test]
    fn prebuild_compiles_but_does_not_run_and_enter_reuses_it() {
        let (src, build) = site("pre", "int main(void){return 0;}");
        let tc = FakeToolchain { write_exe: true, ..Default::default() };
        build::prebuild(&tc, &src, &build);
        assert_eq!(compiles(&tc), 1);
        assert!(tc.calls.lock().unwrap().iter().all(|c| !c.starts_with("run")));
        execute(&tc, &src, &build);
        assert_eq!(compiles(&tc), 1);
    }

    /// A run that arrives while the same file prebuilds waits and does not start a second gcc.
    #[test]
    fn a_run_waits_for_the_prebuild_of_the_same_file() {
        use std::sync::Arc;
        struct Slow(FakeToolchain);
        impl Toolchain for Slow {
            fn compile(&self, src: &Path, helper: &Path, exe: &Path) -> io::Result<Compiled> {
                std::thread::sleep(Duration::from_millis(150));
                self.0.compile(src, helper, exe)
            }
            fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, _cancel: Cancel) -> io::Result<Ran> {
                self.0.run(exe, cwd, stdin, _cancel)
            }
        }
        let (src, build) = site("wait", "int main(void){return 0;}");
        let tc = Arc::new(Slow(FakeToolchain { write_exe: true, ..Default::default() }));
        let pre = {
            let (tc, src, build) = (tc.clone(), src.clone(), build.clone());
            std::thread::spawn(move || build::prebuild(&*tc, &src, &build))
        };
        std::thread::sleep(Duration::from_millis(40));
        let out = execute(&*tc, &src, &build);
        pre.join().unwrap();
        assert!(out.compiled());
        assert_eq!(compiles(&tc.0), 1);
    }

    #[test]
    fn every_compile_gets_the_unbuffering_helper() {
        let (src, build) = site("helper", "int main(void){return 0;}");
        let tc = FakeToolchain { write_exe: true, ..Default::default() };
        execute(&tc, &src, &build);
        let calls = tc.calls.lock().unwrap();
        assert!(calls[0].contains(&format!("+ {}", build.join(HELPER_NAME).display())), "{}", calls[0]);
        assert_eq!(std::fs::read_to_string(build.join(HELPER_NAME)).unwrap(), HELPER_SRC);
        assert!(HELPER_SRC.contains("setvbuf(stdout, NULL, _IONBF, 0)") && HELPER_SRC.contains("#include <stdio.h>"));
    }

    fn gcc_on_path() -> bool {
        Command::new("gcc").arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
    }

    /// Real gcc (skipped without one): what a program printed before it crashed is kept, and the
    /// helper adds no diagnostics and no file name to them.
    #[test]
    fn output_before_a_crash_survives_and_the_helper_is_silent() {
        if !gcc_on_path() {
            return;
        }
        let code = "#include <stdio.h>\nint main(void)\n{\n    printf(\"vor dem Absturz\\n\");\n    *(volatile int *)0 = 1;\n    return 0;\n}\n";
        let (src, build) = site("crash", code);
        let out = execute(&Gcc::new("gcc"), &src, &build);
        assert!(out.compiled(), "{out:?}");
        assert!(out.diags.iter().all(|d| !d.message.contains("pp_unbuffered")), "{:?}", out.diags);
        let run = out.run.unwrap();
        assert_eq!(run.stdout, "vor dem Absturz\n", "the line printed before the crash is not lost");
        assert_ne!(run.code, Some(0));
    }

    #[test]
    fn a_clean_program_has_no_diagnostics_from_the_helper() {
        if !gcc_on_path() {
            return;
        }
        let (src, build) = site("clean", "int main(void)
{
    return 0;
}
");
        let c = Gcc::new("gcc").compile(&src, &build_helper(&build), &build.join("clean.exe")).unwrap();
        assert!(c.ok && c.stderr.trim().is_empty(), "{:?}", c.stderr);
    }

    fn build_helper(build: &Path) -> PathBuf {
        std::fs::create_dir_all(build).unwrap();
        let p = build.join(HELPER_NAME);
        std::fs::write(&p, HELPER_SRC).unwrap();
        p
    }

    /// A runaway program is stopped the moment a newer run is waiting, not after the timeout.
    struct Spinner;
    impl Toolchain for Spinner {
        fn compile(&self, _: &Path, _: &Path, exe: &Path) -> io::Result<Compiled> {
            std::fs::create_dir_all(exe.parent().unwrap())?;
            std::fs::write(exe, b"exe")?;
            Ok(Compiled { ok: true, stderr: String::new() })
        }
        fn run(&self, _: &Path, _: &Path, _: Option<&str>, cancel: Cancel) -> io::Result<Ran> {
            let start = Instant::now();
            while !cancel() && start.elapsed() < TIMEOUT {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(Ran { code: None, millis: start.elapsed().as_millis(), ..Ran::default() })
        }
    }

    #[test]
    fn a_newer_run_stops_the_running_program_at_once() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (src, build) = site("cancel", "int main(void){for(;;);}");
        let flag = AtomicBool::new(false);
        let t = Instant::now();
        let out = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(100));
                flag.store(true, Ordering::SeqCst);
            });
            execute_cancellable(&Spinner, &src, &build, &|| flag.load(Ordering::SeqCst))
        });
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        assert_eq!(out.run.unwrap().code, None);
    }

    /// Real gcc (skipped without one): the process is killed within a few polls.
    #[test]
    fn a_real_runaway_program_is_killed_on_cancel() {
        if !gcc_on_path() {
            return;
        }
        use std::sync::atomic::{AtomicBool, Ordering};
        let (src, build) = site("spin", "int main(void)
{
    for (;;) {}
}
");
        let flag = AtomicBool::new(false);
        let t = Instant::now();
        let out = std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                flag.store(true, Ordering::SeqCst);
            });
            execute_cancellable(&Gcc::new("gcc"), &src, &build, &|| flag.load(Ordering::SeqCst))
        });
        assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
        assert_eq!(out.run.unwrap().code, None);
    }

    #[test]
    fn the_input_reaches_the_program() {
        let tc = FakeToolchain::default();
        execute_with_input(&tc, &src(), &build_dir("stdin"), Some("12
"), &|| false);
        assert_eq!(tc.stdin.lock().unwrap().as_deref(), Some("12
"));
        execute(&tc, &src(), &build_dir("stdin"));
        assert_eq!(*tc.stdin.lock().unwrap(), None, "no input given: an empty one");
    }

    /// Real gcc (skipped without one): scanf reads what was piped in; without input it gets EOF.
    #[test]
    fn a_real_program_reads_the_given_input() {
        if !gcc_on_path() {
            return;
        }
        let code = r#"#include <stdio.h>
int main(void)
{
    int x = -1;
    int n = scanf("%d", &x);
    printf("%d %d\n", n, x);
    return 0;
}
"#;
        let (src, build) = site("stdin-real", code);
        let gcc = Gcc::new("gcc");
        let with = execute_with_input(&gcc, &src, &build, Some("42\n"), &|| false);
        assert_eq!(with.run.unwrap().stdout, "1 42\n");
        let without = execute(&gcc, &src, &build);
        assert_eq!(without.run.unwrap().stdout, "-1 -1\n");
    }

    #[test]
    fn a_warning_about_an_unset_value_is_noticed() {
        let warn = |flag: &str| Outcome {
            diags: vec![Diag { kind: Kind::Warning, file: "p.c".into(), line: 4, col: 5, message: "x".into(), flag: Some(flag.into()) }],
            run: Some(Ran::default()),
            ..Outcome::default()
        };
        assert!(warn("-Wuninitialized").uninitialized());
        assert!(warn("-Wmaybe-uninitialized").uninitialized());
        assert!(!warn("-Woverflow").uninitialized());
        assert!(!Outcome { run: None, ..warn("-Wuninitialized") }.uninitialized(), "no run, nothing printed");
    }

    #[test]
    fn a_failed_link_without_main_is_explained() {
        let raw = "crt0.o: in function `__main': undefined reference to `WinMain'
collect2: error: ld returned 1 exit status
";
        for (code, want) in [("", "p.c ist leer – schreib zuerst int main(void) { … }"), ("int f(void){return 1;}", "Es fehlt die Funktion main")] {
            let (src, build) = site("nomain", code);
            let tc = FakeToolchain::default();
            *tc.compile.lock().unwrap() = Some(Ok(Compiled { ok: false, stderr: raw.into() }));
            let out = execute(&tc, &src, &build);
            assert_eq!(out.explained.as_deref(), Some(want));
            assert!(out.raw_error.is_some(), "the raw text stays for the dim lines");
        }
    }
}
