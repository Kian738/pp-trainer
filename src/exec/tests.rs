//! Tests of [`super`]: compile cache, helper, cancel, input.

use super::fake::FakeToolchain;
use super::*;
use std::process::{Command, Stdio};
use std::time::Instant;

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
        fn run(&self, e: &Path, c: &Path, i: Option<&str>, a: &[String], x: Cancel) -> io::Result<Ran> {
            self.0.run(e, c, i, a, x)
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
        fn run(&self, exe: &Path, cwd: &Path, stdin: Option<&str>, args: &[String], _cancel: Cancel) -> io::Result<Ran> {
            self.0.run(exe, cwd, stdin, args, _cancel)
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
    fn run(&self, _: &Path, _: &Path, _: Option<&str>, _: &[String], cancel: Cancel) -> io::Result<Ran> {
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

#[test]
fn the_arguments_reach_the_program() {
    let tc = FakeToolchain::default();
    let args = vec!["eins".to_string(), "zwei".to_string()];
    execute_with_args(&tc, &src(), &build_dir("args"), None, &args, &|| false);
    assert_eq!(*tc.args.lock().unwrap(), args);
    execute(&tc, &src(), &build_dir("args"));
    assert!(tc.args.lock().unwrap().is_empty(), "no arguments given: none");
    execute_with_input(&tc, &src(), &build_dir("args"), Some("1\n"), &|| false);
    assert!(tc.args.lock().unwrap().is_empty());
}

/// Real gcc (skipped without one): argv holds the program name and then the given arguments.
#[test]
fn a_real_program_sees_its_arguments() {
    if !gcc_on_path() {
        return;
    }
    let code = "#include <stdio.h>\nint main(int argc, char *argv[])\n{\n    printf(\"%d\", argc);\n    for (int i = 1; i < argc; i++) printf(\" [%s]\", argv[i]);\n    printf(\"\\n\");\n    return 0;\n}\n";
    let (src, build) = site("argv-real", code);
    let gcc = Gcc::new("gcc");
    let args = vec!["eins".to_string(), "zwei drei".to_string()];
    let with = execute_with_args(&gcc, &src, &build, None, &args, &|| false);
    assert_eq!(with.run.unwrap().stdout, "3 [eins] [zwei drei]\n");
    let without = execute(&gcc, &src, &build);
    assert_eq!(without.run.unwrap().stdout, "1\n");
}

/// Real gcc on Windows (skipped without one): an umlaut in argv arrives as UTF-8 (5 bytes
/// for `fünf`) when the compiler is MinGW with `windres`; in every case pp reads it back as `fünf`.
#[cfg(windows)]
#[test]
fn a_real_program_gets_utf8_argv_on_windows() {
    if !gcc_on_path() {
        return;
    }
    let code = "#include <stdio.h>\n#include <string.h>\nint main(int argc, char *argv[])\n{\n    if (argc > 1) printf(\"%s %d\\n\", argv[1], (int)strlen(argv[1]));\n    return 0;\n}\n";
    let (src, build) = site("argv-utf8", code);
    let gcc = Gcc::new("gcc");
    let out = execute_with_args(&gcc, &src, &build, None, &["fünf".to_string()], &|| false);
    let stdout = out.run.expect("ran").stdout;
    if utf8::windres_for("gcc").is_some() {
        assert_eq!(stdout, "fünf 5\n", "manifest embedded: argv is UTF-8");
    } else {
        assert!(stdout.starts_with("fünf "), "fallback decoder reads the ANSI bytes: {stdout:?}");
    }
}
