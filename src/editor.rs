//! Opening files: in VS Code when it is there (reusing the current window), else with the
//! system's default program.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// A command to start. Built without side effects, so it is tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
}

/// `code -r <root> -g <file>:<line>`: the course folder as workspace, the file focused. `-r`
/// reuses the window pp runs in when it is VS Code's terminal.
pub fn code_command(root: &Path, file: &Path, line: usize) -> Cmd {
    let args = vec!["-r".to_string(), root.to_string_lossy().into_owned(), "-g".into(), format!("{}:{}", file.display(), line.max(1))];
    #[cfg(windows)]
    {
        // `code` is a .cmd shim on Windows.
        let mut all = vec!["/C".to_string(), "code".to_string()];
        all.extend(args);
        Cmd { program: "cmd".into(), args: all }
    }
    #[cfg(not(windows))]
    Cmd { program: "code".into(), args }
}

/// The system's own opener for a file (figures, or any file without VS Code).
pub fn os_open_command(path: &Path) -> Cmd {
    let p = path.to_string_lossy().into_owned();
    #[cfg(windows)]
    return Cmd { program: "cmd".into(), args: vec!["/C".into(), "start".into(), String::new(), p] };
    #[cfg(target_os = "macos")]
    return Cmd { program: "open".into(), args: vec![p] };
    #[cfg(not(any(windows, target_os = "macos")))]
    Cmd { program: "xdg-open".into(), args: vec![p] }
}

fn command(cmd: &Cmd) -> Command {
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

static CODE: OnceLock<bool> = OnceLock::new();

/// Tries `code --version` once on a background thread; startup does not wait for it.
pub fn probe_code() {
    std::thread::spawn(|| {
        let probe = code_version_command();
        let ok = command(&probe).status().is_ok_and(|s| s.success());
        let _ = CODE.set(ok);
    });
}

fn code_version_command() -> Cmd {
    #[cfg(windows)]
    return Cmd { program: "cmd".into(), args: vec!["/C".into(), "code".into(), "--version".into()] };
    #[cfg(not(windows))]
    Cmd { program: "code".into(), args: vec!["--version".into()] }
}

/// `Some(true/false)` once the probe is done, `None` while it still runs.
pub fn has_code() -> Option<bool> {
    CODE.get().copied()
}

/// Opens `file` at `line`: VS Code when the probe found it, else the OS opener.
pub fn open_file(root: &Path, file: &Path, line: usize) {
    let cmd = if has_code() == Some(true) { code_command(root, file, line) } else { os_open_command(file) };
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
        let c = code_command(Path::new("/pp"), Path::new("/pp/04.05a_main/p.c"), 7);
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
        let c = code_command(Path::new("/pp"), Path::new("/pp/a/p.c"), 0);
        assert!(c.args.last().unwrap().ends_with("p.c:1"));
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
