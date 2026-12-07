//! Opening files: in VS Code when it is there (reusing the current window), else with the
//! system's default program.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// A command to start. Built without side effects, so it is tested.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    /// Runs Code.exe as plain node (`ELECTRON_RUN_AS_NODE=1`), as the `code.cmd` shim does.
    pub node: bool,
}

/// VS Code's own executable and its command-line script, read from the `code.cmd` shim once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    pub exe: PathBuf,
    pub cli: PathBuf,
}

/// The two quoted paths of the shim's start line, `%~dp0` resolved to the shim's folder:
/// starting them directly skips cmd.exe and the PATH search (about 100 ms of the 250 ms).
pub fn shim_target(shim: &Path, text: &str) -> Option<Launch> {
    let dir = shim.parent()?;
    let line = text.lines().find(|l| l.contains("cli.js"))?;
    let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
    let [exe, cli, ..] = quoted[..] else { return None };
    let at = |q: &str| -> Option<PathBuf> {
        let rest = q.strip_prefix("%~dp0")?;
        Some(rest.split(['/', '\\']).filter(|s| !s.is_empty()).fold(dir.to_path_buf(), |p, s| if s == ".." { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p.join(s) }))
    };
    Some(Launch { exe: at(exe)?, cli: at(cli)? })
}

/// `code -r <root> -g <file>:<line>`: the course folder as workspace, the file focused. `-r`
/// reuses the window pp runs in when it is VS Code's terminal.
pub fn code_command(launch: Option<&Launch>, root: &Path, file: &Path, line: usize) -> Cmd {
    let args = vec!["-r".to_string(), root.to_string_lossy().into_owned(), "-g".into(), format!("{}:{}", file.display(), line.max(1))];
    if let Some(l) = launch {
        let mut all = vec![l.cli.to_string_lossy().into_owned()];
        all.extend(args);
        return Cmd { program: l.exe.to_string_lossy().into_owned(), args: all, node: true };
    }
    #[cfg(windows)]
    {
        // `code` is a .cmd shim on Windows.
        let mut all = vec!["/C".to_string(), "code".to_string()];
        all.extend(args);
        Cmd { program: "cmd".into(), args: all, ..Cmd::default() }
    }
    #[cfg(not(windows))]
    Cmd { program: "code".into(), args, ..Cmd::default() }
}

/// The system's own opener for a file (figures, or any file without VS Code).
pub fn os_open_command(path: &Path) -> Cmd {
    let p = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    return Cmd { program: "cmd".into(), args: vec!["/C".into(), "start".into(), String::new(), p], ..Cmd::default() };
    #[cfg(target_os = "macos")]
    return Cmd { program: "open".into(), args: vec![p], ..Cmd::default() };
    #[cfg(not(any(windows, target_os = "macos")))]
    Cmd { program: "xdg-open".into(), args: vec![p], ..Cmd::default() }
}

fn command(cmd: &Cmd) -> Command {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if cmd.node {
        c.env("ELECTRON_RUN_AS_NODE", "1").env_remove("VSCODE_DEV");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

static CODE: OnceLock<bool> = OnceLock::new();
static LAUNCH: OnceLock<Option<Launch>> = OnceLock::new();

/// Finds VS Code once on a background thread; startup does not wait for it. On Windows the
/// shim's target is read and kept; elsewhere, or when that fails, `code --version` decides.
pub fn probe_code() {
    std::thread::spawn(|| {
        let direct = find_launch();
        let ok = direct.is_some() || command(&code_version_command()).status().is_ok_and(|s| s.success());
        let _ = LAUNCH.set(direct);
        let _ = CODE.set(ok);
    });
}

fn find_launch() -> Option<Launch> {
    if !cfg!(windows) {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    let shim = std::env::split_paths(&path).map(|d| d.join("code.cmd")).find(|p| p.is_file())?;
    let l = shim_target(&shim, &std::fs::read_to_string(&shim).ok()?)?;
    (l.exe.is_file() && l.cli.is_file()).then_some(l)
}

fn code_version_command() -> Cmd {
    #[cfg(windows)]
    return Cmd { program: "cmd".into(), args: vec!["/C".into(), "code".into(), "--version".into()], ..Cmd::default() };
    #[cfg(not(windows))]
    Cmd { program: "code".into(), args: vec!["--version".into()], ..Cmd::default() }
}

/// `Some(true/false)` once the probe is done, `None` while it still runs.
pub fn has_code() -> Option<bool> {
    CODE.get().copied()
}

/// Opens `file` at `line`: VS Code when the probe found it, else the OS opener.
pub fn open_file(root: &Path, file: &Path, line: usize) {
    let launch = LAUNCH.get().and_then(Option::as_ref);
    let cmd = if has_code() == Some(true) { code_command(launch, root, file, line) } else { os_open_command(file) };
    let _ = command(&cmd).spawn();
}

/// `05.06l_pi/p.c:6`: the file relative to the process folder when it lies under it (forward
/// slashes), else the full path. VS Code's terminal turns `path:line` into a clickable file link.
pub fn location(file: &Path, cwd: Option<&Path>, line: usize) -> String {
    let line = line.max(1);
    match cwd.and_then(|c| file.strip_prefix(c).ok()) {
        Some(rel) if rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) => {
            let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            format!("{}:{line}", parts.join("/"))
        }
        _ => format!("{}:{line}", file.display()),
    }
}

/// Opens a figure with the OS opener (full size, in the viewer).
pub fn open_external(path: &Path) {
    let _ = command(&os_open_command(path)).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_opens_the_course_with_the_file_focused() {
        let c = code_command(None, Path::new("/pp"), Path::new("/pp/04.05a_main/p.c"), 7);
        let at = c.args.iter().position(|a| a == "-r").unwrap();
        assert_eq!(c.args[at + 1], "/pp");
        let g = c.args.iter().position(|a| a == "-g").unwrap();
        assert!(c.args[g + 1].ends_with("p.c:7"), "{:?}", c.args);
    }

    #[test]
    fn the_location_is_relative_under_the_cwd_and_absolute_elsewhere() {
        let cwd = Path::new("/course");
        assert_eq!(location(Path::new("/course/05.06l_pi/p.c"), Some(cwd), 6), "05.06l_pi/p.c:6");
        assert_eq!(location(Path::new("/other/p.c"), Some(cwd), 1), "/other/p.c:1");
        assert_eq!(location(Path::new("/course/a/p.c"), None, 2), "/course/a/p.c:2");
        assert_eq!(location(Path::new("/course/a/p.c"), Some(cwd), 0), "a/p.c:1", "line is at least 1");
    }

    #[test]
    fn line_is_at_least_one() {
        let c = code_command(None, Path::new("/pp"), Path::new("/pp/a/p.c"), 0);
        assert!(c.args.last().unwrap().ends_with("p.c:1"));
    }

    /// On a machine with VS Code on PATH: `cargo test -- --ignored the_real`.
    #[test]
    #[ignore]
    fn the_real_shim_resolves_to_existing_files() {
        let l = find_launch().expect("code.cmd on PATH");
        let mut out = command(&Cmd { program: l.exe.to_string_lossy().into_owned(), args: vec![l.cli.to_string_lossy().into_owned(), "--version".into()], node: true });
        assert!(out.status().unwrap().success());
    }

    #[test]
    fn the_shim_is_skipped_and_code_exe_runs_its_cli_directly() {
        let shim = Path::new("/vs/bin/code.cmd");
        let text = "@echo off\r\nsetlocal\r\nset ELECTRON_RUN_AS_NODE=1\r\n\"%~dp0..\\Code.exe\" \"%~dp0..\\fd90a6deb0\\resources\\app\\out\\cli.js\" %*\r\nendlocal\r\n";
        let l = shim_target(shim, text).unwrap();
        assert_eq!(l.exe, Path::new("/vs").join("Code.exe"));
        assert_eq!(l.cli, Path::new("/vs").join("fd90a6deb0").join("resources").join("app").join("out").join("cli.js"));
        assert_eq!(shim_target(shim, "@echo off\r\n"), None);
        let c = code_command(Some(&l), Path::new("/pp"), Path::new("/pp/a/p.c"), 3);
        assert!(c.node && c.program.ends_with("Code.exe"));
        assert!(c.args[0].ends_with("cli.js") && c.args[1] == "-r", "{:?}", c.args);
    }

    #[test]
    fn the_os_opener_matches_the_platform() {
        let c = os_open_command(Path::new("/x/fig.png"));
        #[cfg(windows)]
        assert_eq!((c.program.as_str(), c.args[..3].to_vec()), ("cmd", vec!["/C".to_string(), "start".into(), String::new()]));
        #[cfg(target_os = "macos")]
        assert_eq!(c.program, "open");
        #[cfg(not(any(windows, target_os = "macos")))]
        assert_eq!(c.program, "xdg-open");
        assert!(c.args.last().unwrap().ends_with("fig.png"));
    }
}
