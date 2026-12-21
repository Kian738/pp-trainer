//! Compile and run one `.c` file. The process work sits behind [`Toolchain`].

use crate::build;
pub mod compiler;
mod gcc;
pub mod utf8;
#[cfg(test)]
mod tests;
pub use gcc::Gcc;
use crate::diag::{self, Diag, Kind};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Same flags as the course's `.vscode/run-c.ps1`.
pub const GCC_FLAGS: [&str; 6] = ["-std=c2x", "-Wall", "-Wextra", "-Wpedantic", "-g", "-O0"];
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// A compiler that takes longer than this is killed.
pub const COMPILE_TIMEOUT: Duration = Duration::from_secs(30);
/// Shown when the compiler is missing.
pub const NO_COMPILER: &str = "Kein Compiler gefunden – clang oder gcc installieren oder PP_CC setzen";
pub const COMPILE_TIMED_OUT: &str = "Kompilieren abgebrochen (30 s)";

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

pub trait Toolchain: Send + Sync {
    /// `helper` is the translation unit with [`HELPER_SRC`], compiled together with `src`.
    fn compile(&self, src: &Path, helper: &Path, exe: &Path) -> io::Result<Compiled>;
    /// Name and major version of the compiler (`gcc 13`), for messages. `None` when unknown.
    fn label(&self) -> Option<String> {
        None
    }
    /// `stdin` is what the program reads (closed after it); `None` gives it an empty input.
    /// `cancel` turns true when a newer run is waiting: the program is stopped at once.
    fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, args: &[String], cancel: Cancel) -> io::Result<Ran>;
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
    execute_with_args(tc, src, build_dir, None, &[], cancel)
}

/// [`execute_cancellable`] with `stdin` as the program's input.
pub fn execute_with_input(tc: &dyn Toolchain, src: &Path, build_dir: &Path, stdin: Option<&str>, cancel: Cancel) -> Outcome {
    execute_with_args(tc, src, build_dir, stdin, &[], cancel)
}

/// [`execute_with_input`] that also starts the program with `args` (`./p a b`).
pub fn execute_with_args(tc: &dyn Toolchain, src: &Path, build_dir: &Path, stdin: Option<&str>, args: &[String], cancel: Cancel) -> Outcome {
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
    match tc.run(&exe, cwd, stdin, args, cancel) {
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
        /// The arguments of the last run.
        pub args: Mutex<Vec<String>>,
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
        fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, args: &[String], _cancel: Cancel) -> io::Result<Ran> {
            self.calls.lock().unwrap().push(format!("run {} in {}", exe.display(), cwd.display()));
            *self.stdin.lock().unwrap() = stdin.map(str::to_string);
            *self.args.lock().unwrap() = args.to_vec();
            self.run.lock().unwrap().take().unwrap_or(Ok(Ran::default()))
        }
    }
}

