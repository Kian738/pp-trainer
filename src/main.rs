//! `pp [course folder]`: the terminal around [`pp::app::App`].

use pp::app::{App, Effect, Job, Key};
use pp::catalog::FsSource;
use pp::exec::{self, Gcc, Outcome};
use pp::session::FileMarker;
use pp::state::{self, JsonStore, Store};
use pp::{keys, ui, watch};
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, MouseButton, MouseEventKind};
use ratatui::crossterm::execute;
use ratatui::layout::Position;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

/// Saves arrive as bursts of events; wait this long after the last one.
const SETTLE: Duration = Duration::from_millis(150);

fn main() {
    if let Err(e) = run() {
        eprintln!("pp: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("-h" | "--help")) {
        println!("pp [Kursordner]   Ordner mit den Beispielen (04.05a_…). Ohne Angabe: aktueller Ordner oder der letzte.");
        return Ok(());
    }
    let home = state::home();
    let store = JsonStore::in_home(&home);
    let root = find_root(arg.map(PathBuf::from), store.load().root)?;
    let mut app = App::new(
        Box::new(FsSource::new(&root)),
        Box::new(store),
        Box::new(FileMarker::in_home(&home)),
        chrono::Local::now().date_naive(),
    )
    .map_err(|e| format!("{}: {e}", root.display()))?;
    app.state.root = Some(root.clone());

    let (job_tx, job_rx) = mpsc::channel::<Job>();
    let (done_tx, done_rx) = mpsc::channel::<(Job, Outcome)>();
    let build = exec::build_dir(&home);
    std::thread::spawn(move || worker(job_rx, done_tx, build));
    let (ev_tx, ev_rx) = mpsc::channel();
    // Without a watcher pp still works; saves just do not rerun.
    let _watcher = watch::start(&root, ev_tx).ok();

    let mut term = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableMouseCapture);
    let result = event_loop(&mut term, &mut app, &root, &job_tx, &done_rx, &ev_rx);
    let _ = execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    app.shutdown();
    result
}

/// The course folder: the argument, else the current folder (or its parent, when he
/// starts pp inside an example), else the one from last time.
fn find_root(arg: Option<PathBuf>, last: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(a) = arg {
        let a = exec::plain(&std::fs::canonicalize(&a).map_err(|e| format!("{}: {e}", a.display()))?);
        return if FsSource::looks_like_course(&a) {
            Ok(a)
        } else {
            Err(format!("{} enthält keine Beispiele wie 04.05a_…", a.display()))
        };
    }
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let candidates = [Some(cwd.clone()), cwd.parent().map(Path::to_path_buf), last];
    candidates
        .into_iter()
        .flatten()
        .find(|p| FsSource::looks_like_course(p))
        .ok_or_else(|| "Kein Kursordner gefunden. Aufruf: pp <Ordner mit 04.05a_… usw.>".into())
}

fn worker(jobs: Receiver<Job>, done: Sender<(Job, Outcome)>, build: PathBuf) {
    for job in jobs {
        let out = exec::execute(&Gcc, &job.path, &build);
        if done.send((job, out)).is_err() {
            break;
        }
    }
}

fn event_loop(
    term: &mut ratatui::DefaultTerminal,
    app: &mut App,
    root: &Path,
    jobs: &Sender<Job>,
    done: &Receiver<(Job, Outcome)>,
    fs_events: &Receiver<notify::Event>,
) -> Result<(), String> {
    let err = |e: std::io::Error| e.to_string();
    let mut hits = ui::Hits::new();
    let mut batch: Vec<notify::Event> = Vec::new();
    let mut last_fs = Instant::now();
    loop {
        app.today = chrono::Local::now().date_naive();
        term.draw(|f| hits = ui::draw(f, app)).map_err(err)?;

        let mut effects = Vec::new();
        if event::poll(Duration::from_millis(100)).map_err(err)? {
            // Drain what is queued so fast typing does not cost a frame per key.
            loop {
                let key = match event::read().map_err(err)? {
                    Event::Key(k) => keys::map(k),
                    Event::Mouse(m) => match m.kind {
                        MouseEventKind::Down(MouseButton::Left) => {
                            let at = Position { x: m.column, y: m.row };
                            hits.iter().find(|(r, _)| r.contains(at)).map(|h| h.1)
                        }
                        MouseEventKind::ScrollUp => Some(Key::Up),
                        MouseEventKind::ScrollDown => Some(Key::Down),
                        _ => None,
                    },
                    _ => None,
                };
                if let Some(key) = key {
                    effects.extend(app.on_key(key));
                }
                if effects.contains(&Effect::Quit) || !event::poll(Duration::ZERO).map_err(err)? {
                    break;
                }
            }
        }
        while let Ok((job, out)) = done.try_recv() {
            app.on_outcome(&job, out);
        }
        while let Ok(ev) = fs_events.try_recv() {
            batch.push(ev);
            last_fs = Instant::now();
        }
        if !batch.is_empty() && last_fs.elapsed() >= SETTLE {
            let (changes, structure) = watch::changes(root, &batch);
            batch.clear();
            if !changes.is_empty() || structure {
                effects.extend(app.on_changes(&changes, structure));
            }
        }
        for fx in effects {
            match fx {
                Effect::Quit => return Ok(()),
                Effect::Run(job) => {
                    let _ = jobs.send(job);
                }
                Effect::Open(path) => open_in_editor(&path),
            }
        }
    }
}

/// VS Code if it is on PATH, else whatever Windows opens `.c` files with.
fn open_in_editor(path: &Path) {
    use std::process::{Command, Stdio};
    let p = path.to_string_lossy().into_owned();
    let has_code = Command::new("where").arg("code").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let args: Vec<&str> = if has_code { vec!["/C", "code", "-r", &p] } else { vec!["/C", "start", "", &p] };
    let _ = Command::new("cmd").args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}
