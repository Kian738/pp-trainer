//! `pp [course folder]`: the terminal around [`pp::app::App`].

use pp::app::{App, Effect, Job};
use pp::catalog::FsSource;
use pp::content::FsContent;
use pp::exec::{self, Gcc, Outcome};
use pp::figures::Gallery;
use pp::session::FileMarker;
use pp::state::{self, JsonStore, Store};
use pp::term::Env;
use pp::{cli, course, editor, keys, restore, start, ui, watch};
use ratatui::crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, MouseButton, MouseEventKind};
use ratatui::crossterm::terminal::{BeginSynchronizedUpdate, EndSynchronizedUpdate};
use ratatui::crossterm::{execute, terminal};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Saves arrive as bursts of events; wait this long after the last one.
const SETTLE: Duration = Duration::from_millis(150);

/// Lines the wheel moves per notch.
const WHEEL: usize = 3;

fn main() {
    // Copies of "Zahl ziehen": this window's go when it ends, a hard-closed window's after a day.
    pp::variant::sweep(&std::env::temp_dir().join("pp-variant"), std::time::Duration::from_secs(24 * 3600));
    let result = run();
    let _ = std::fs::remove_dir_all(pp::variant::root());
    if let Err(e) = result {
        let width = terminal::size().map_or(80, |s| s.0 as usize).saturating_sub(4);
        eprintln!("pp: {}", cli::wrap(&e, width));
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("-V" | "--version")) {
        println!("pp {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if matches!(arg.as_deref(), Some("-h" | "--help")) {
        println!("pp [Kursordner]   Ordner mit den Beispielen (04.05a_…). Ohne Angabe: aktueller Ordner oder der letzte.");
        println!("PP_CC=<gcc>       anderer Compiler   PP_CONTENT=<Ordner>  Aufgabentexte   PP_NO_MOUSE=1  Maus aus");
        println!("pp --version      Version ausgeben");
        println!("PP_NO_UPDATE=1    keine automatischen Updates (sonst einmal am Tag, im Hintergrund)");
        return Ok(());
    }
    let home = state::home();
    let store = JsonStore::in_home(&home);
    let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
    let dirs = cli::content_dirs(std::env::var_os("PP_CONTENT").map(PathBuf::from), &home);
    let env = Env::from_process();
    let importer = pp::import::find(std::env::current_exe().ok().as_deref(), std::env::var_os("PATH").as_deref());
    let import_to = pp::import::target(&dirs);
    // A content.zip next to pp (or here) fills the content folder before anything reads it.
    let exe = std::env::current_exe().ok();
    // The daily update check starts in the background; an update put in place last time is told once.
    let mut saved = store.load();
    // The content link checks in the same daily round; what it brought is told once at the next start.
    let content = saved.content_link.clone().zip(import_to.clone());
    let updated = pp::update::real::at_start(&home, exe.as_deref(), content);
    let refreshed = import_to.as_deref().and_then(pp::remote::take_news);
    let bundled = import_to.as_deref().and_then(|dest| Some(pp::bundle::install(&pp::bundle::find(exe.as_deref(), &cwd)?, dest)));
    let setup_importer = importer.clone().zip(import_to.clone());
    let has_script = pp::content::ContentSource::script(&FsContent { dirs: dirs.clone() }).is_some();
    let found = cli::find_root(arg.as_deref(), &cwd, saved.root.clone(), Some(course::default_dir()));
    // The setup: without a course (and no argument), or once when the script can still be built.
    let script = match (&setup_importer, has_script) {
        (_, true) => start::Script::Present,
        (None, false) => start::Script::NoImporter,
        (Some(_), false) => start::Script::Missing,
    };
    let show = match &found {
        Ok(_) => !has_script && import_to.is_some() && !saved.setup_seen,
        Err(_) => arg.is_none(),
    };
    let root = if show {
        let st = start::Start::new(course::default_dir(), found.ok(), script);
        let chosen = start::setup_screen(st, setup_importer, import_to.clone()).map_err(|e| e.to_string())?;
        saved.setup_seen = true;
        if chosen.link.is_some() {
            saved.content_link = chosen.link;
        }
        let _ = store.save(&saved);
        match chosen.root {
            Some(root) => root,
            None => return Ok(()),
        }
    } else {
        found?
    };
    let mut app = App::new(
        Box::new(FsSource::new(&root)),
        Box::new(FsContent { dirs }),
        Box::new(store),
        Box::new(FileMarker::in_home(&home)),
        chrono::Local::now().date_naive(),
    )
    .map_err(|e| format!("{}: {e}", root.display()))?;
    app.state.root = Some(root.clone());
    app.set_vscode(env.in_vscode());
    app.set_importer(importer.is_some() && import_to.is_some());
    app.set_clipboard(Box::new(pp::clipboard::SystemClipboard));
    match bundled {
        Some(Ok(pp::bundle::Outcome::Installed { tasks, .. })) => app.notify(format!("✓ {tasks} Aufgabentexte aus {} übernommen", pp::bundle::NAME), 6),
        Some(Err(e)) => app.notify(format!("✗ {e}"), 10),
        _ => {}
    }
    if let Some(news) = refreshed {
        app.notify(format!("✓ {news}"), 6);
    }
    if let Some(news) = updated {
        app.notify(format!("✓ {news}"), 8);
    }
    let term_name = std::env::var("TERM").ok();
    app.still = ui::still(std::env::var_os("NO_COLOR").is_some(), term_name.as_deref(), std::env::var_os("PP_REDUCED_MOTION").is_some());

    let build = exec::build_dir(&home);
    let mut pool = Pool::start(build);
    let (ev_tx, ev_rx) = mpsc::channel();
    // Without a watcher pp still works; saves just do not rerun.
    let _watcher = watch::start(&root, ev_tx).ok();
    editor::probe_code();
    let repo = RepoJobs::start(root.clone());

    let mouse = std::env::var_os("PP_NO_MOUSE").is_none_or(|v| v.is_empty());
    let mut term = ratatui::init();
    if mouse {
        let _ = execute!(std::io::stdout(), EnableMouseCapture);
    }
    // Raw mode is on and nothing has been read yet: the one moment to ask the terminal.
    let asked = Instant::now();
    let mut gallery = Gallery::detect(&env);
    let detect = asked.elapsed();
    app.graphics = gallery.active();
    app.cell = gallery.cell();
    let jobs = Jobs { repo, import: importer.zip(import_to) };
    let result = event_loop(&mut term, &mut app, &mut gallery, &env, &jobs, &mut pool, &ev_rx);
    if mouse {
        let _ = execute!(std::io::stdout(), DisableMouseCapture);
    }
    ratatui::restore();
    app.shutdown();
    if std::env::var_os("PP_TIMING").is_some() {
        eprintln!("pp: Bildabfrage {} ms, Abbildungen {}", detect.as_millis(), if gallery.active() { "inline" } else { "extern" });
    }
    result
}

/// The course repository's background git work: a fetch at start, pulls on request. Results come
/// back on `rx` and are handed to the app by the event loop.
struct RepoJobs {
    root: PathBuf,
    tx: Sender<course::RepoMsg>,
    rx: Receiver<course::RepoMsg>,
}

impl RepoJobs {
    fn start(root: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let (news_tx, dir) = (tx.clone(), root.clone());
        // Offline or slow, the fetch gives up quietly (see `course::FETCH_TIMEOUT`).
        std::thread::spawn(move || {
            let n = course::news(&course::SystemGit, &dir);
            let _ = news_tx.send(course::RepoMsg::News(n));
        });
        RepoJobs { root, tx, rx }
    }

    fn pull(&self) {
        let (tx, dir) = (self.tx.clone(), self.root.clone());
        std::thread::spawn(move || {
            let _ = tx.send(course::RepoMsg::Pulled(course::pull_report(&course::SystemGit, &dir)));
        });
    }
}

/// The background work the menu starts: git in the course folder, the script import
/// (`pp-import` and the folder it writes, when it was found).
struct Jobs {
    repo: RepoJobs,
    import: Option<(PathBuf, PathBuf)>,
}

/// The two background threads. If one dies (a panic in gcc handling, say) it is started again
/// and the app is told, so a run never waits forever.
struct Pool {
    build: PathBuf,
    done_tx: Sender<(Job, Outcome)>,
    done: Receiver<(Job, Outcome)>,
    run: Sender<Job>,
    /// Runs sent and not yet taken by the worker: while there is one, the running program is stopped.
    pending: Arc<AtomicUsize>,
    prebuild: Sender<Job>,
    worker: JoinHandle<()>,
    prebuilder: JoinHandle<()>,
}

impl Pool {
    fn start(build: PathBuf) -> Self {
        let (done_tx, done) = mpsc::channel();
        let pending = Arc::new(AtomicUsize::new(0));
        let (run, worker) = spawn_worker(done_tx.clone(), build.clone(), pending.clone());
        let (prebuild, prebuilder) = spawn_prebuilder(build.clone());
        Pool { build, done_tx, done, run, pending, prebuild, worker, prebuilder }
    }

    /// Restarts what died. True when a run may have been lost.
    fn revive(&mut self) -> bool {
        let mut lost = false;
        if self.worker.is_finished() {
            self.pending = Arc::new(AtomicUsize::new(0));
            (self.run, self.worker) = spawn_worker(self.done_tx.clone(), self.build.clone(), self.pending.clone());
            lost = true;
        }
        if self.prebuilder.is_finished() {
            (self.prebuild, self.prebuilder) = spawn_prebuilder(self.build.clone());
        }
        lost
    }
}

fn spawn_worker(done: Sender<(Job, Outcome)>, build: PathBuf, pending: Arc<AtomicUsize>) -> (Sender<Job>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Job>();
    (tx, std::thread::spawn(move || worker(rx, done, build, pending)))
}

// Two threads: runs never queue behind a prebuild of another file. A run of the file that is
// prebuilding waits for that build (see `pp::build`).
fn spawn_prebuilder(build: PathBuf) -> (Sender<Job>, JoinHandle<()>) {
    let (tx, rx) = mpsc::channel::<Job>();
    (tx, std::thread::spawn(move || prebuilder(rx, build)))
}

fn prebuilder(jobs: Receiver<Job>, build: PathBuf) {
    let mut backlog: Vec<Job> = Vec::new();
    loop {
        if backlog.is_empty() {
            match jobs.recv() {
                Ok(j) => backlog.push(j),
                Err(_) => return,
            }
        }
        // He may have paged on while the last build ran: only the newest pair is still wanted.
        backlog.extend(jobs.try_iter());
        let mut now = pp::build::latest(std::mem::take(&mut backlog)).into_iter();
        if let Some(job) = now.next() {
            pp::build::prebuild(&Gcc::from_env(), &job.path, &build);
        }
        backlog.extend(now);
    }
}

fn worker(jobs: Receiver<Job>, done: Sender<(Job, Outcome)>, build: PathBuf, pending: Arc<AtomicUsize>) {
    for job in jobs {
        pending.fetch_sub(1, Ordering::SeqCst);
        // A newer run is queued behind this one: a runaway program is stopped at once.
        let out = exec::execute_with_args(&Gcc::from_env(), &job.path, &build, job.stdin.as_deref(), &job.args, &|| pending.load(Ordering::SeqCst) > 0);
        if done.send((job, out)).is_err() {
            break;
        }
    }
}

fn event_loop(
    term: &mut ratatui::DefaultTerminal,
    app: &mut App,
    gallery: &mut Gallery,
    env: &Env,
    jobs: &Jobs,
    pool: &mut Pool,
    fs_events: &Receiver<notify::Event>,
) -> Result<(), String> {
    let err = |e: std::io::Error| e.to_string();
    let repo = &jobs.repo;
    let root: &Path = &repo.root;
    let mut hits = ui::Hits::default();
    let mut batch: Vec<notify::Event> = Vec::new();
    let mut last_fs = Instant::now();
    let mut tip_offered = false;
    // The first example is shown before the loop starts (its VS Code open waits for the probe).
    let mut effects = app.take_effects();
    let mut dirty = true;
    let mut pointer: Option<(u16, u16)> = None;
    // Sixel figures move with the text when the terminal shifts the screen itself; margins
    // left and right only where they are known to work (Windows Terminal, not inside tmux).
    let columns = std::env::var_os("WT_SESSION").is_some() && std::env::var_os("TMUX").is_none();
    let mut painter = pp::scroll_region::Painter::new(gallery.sixel_rows(), columns);
    loop {
        // A figure finished encoding in the background: show it.
        dirty |= gallery.poll();
        app.today = chrono::Local::now().date_naive();
        app.code_probe = editor::has_code();
        if !tip_offered && let Some(found) = editor::has_code() {
            tip_offered = true;
            app.offer_vscode_tip(env.in_vscode(), found);
        }
        // The dot of a write task pulses: a change of phase is a change of the screen.
        let blink = ui::blink_on(unix_millis());
        if app.pulses() && blink != app.blink {
            app.blink = blink;
            dirty = true;
        }
        if dirty {
            // One frame is one update: the terminal shows it whole (DEC 2026), so a figure that
            // moves is never seen erased and not yet redrawn. Terminals without it ignore this.
            let _ = execute!(std::io::stdout(), BeginSynchronizedUpdate);
            let drawn = painter.draw(term, |f| {
                hits = ui::draw_with(f, app, gallery);
                hits.drawn
            });
            let _ = execute!(std::io::stdout(), EndSynchronizedUpdate);
            drawn.map_err(err)?;
            dirty = false;
            // The screen changed under a resting pointer (resize, a box closed): what it is on now.
            if let Some((x, y)) = pointer {
                dirty = app.rehover(hits.spot(x, y));
            }
        }

        // While a figure is encoding the loop looks for it sooner.
        let wait = if gallery.busy() { 15 } else { 100 };
        if event::poll(Duration::from_millis(wait)).map_err(err)? {
            // Drain what is queued so fast typing does not cost a frame per key.
            loop {
                match event::read().map_err(err)? {
                    Event::Key(k) => {
                        dirty = true;
                        if let Some(key) = keys::map(k) {
                            app.keys_take_over();
                            effects.extend(app.on_key(key));
                        }
                    }
                    // A pointer that only moves redraws only when it is over something new.
                    Event::Mouse(m) => match m.kind {
                        // Some terminals repeat Moved for the same cell: that is not a move.
                        MouseEventKind::Moved if pointer != Some((m.column, m.row)) => {
                            pointer = Some((m.column, m.row));
                            dirty |= app.on_hover(hits.spot(m.column, m.row));
                        }
                        MouseEventKind::Drag(MouseButton::Left) if app.dragging => {
                            let width = (m.column + 1).saturating_sub(hits.code.x);
                            dirty |= app.drag_to(width, hits.auto_code);
                        }
                        MouseEventKind::Drag(MouseButton::Left) if app.dragging_output => {
                            // The pane runs from the pointer's row down to the bottom of the code column.
                            let rows = hits.output.bottom().saturating_sub(m.row);
                            dirty |= app.drag_output_to(rows, hits.auto_output);
                        }
                        MouseEventKind::Drag(MouseButton::Left) if app.number_held() => dirty |= app.number_drag_to(m.column),
                        MouseEventKind::Drag(MouseButton::Left) if app.reader_dragging() => dirty |= app.reader_drag_to(m.row),
                        MouseEventKind::Up(MouseButton::Left) => {
                            let held = app.number_held();
                            dirty |= app.end_drag() | held;
                            effects.extend(app.end_number_drag());
                        }
                        MouseEventKind::Down(MouseButton::Left) => {
                            dirty = true;
                            pointer = Some((m.column, m.row));
                            match hits.spot(m.column, m.row) {
                                Some(pp::app::Hover::Scrollbar) if app.reader.is_some() => app.reader_press(m.row),
                                Some(pp::app::Hover::Number(i)) => app.press_number(i, m.column),
                                spot => effects.extend(app.on_click(spot)),
                            }
                        }
                        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                            dirty = true;
                            let up = m.kind == MouseEventKind::ScrollUp;
                            for key in repeat(hits.wheel(m.column, m.row, up)) {
                                effects.extend(app.on_key(key));
                            }
                        }
                        _ => {}
                    },
                    // Resizes and the like: draw again.
                    _ => dirty = true,
                }
                if effects.contains(&Effect::Quit) || !event::poll(Duration::ZERO).map_err(err)? {
                    break;
                }
            }
        }
        if app.toast_expired() {
            dirty = true;
        }
        if pool.revive() {
            app.on_worker_lost();
        }
        while let Ok((job, out)) = pool.done.try_recv() {
            app.on_outcome(&job, out);
            dirty = true;
        }
        while let Ok(ev) = fs_events.try_recv() {
            batch.push(ev);
            last_fs = Instant::now();
        }
        if !batch.is_empty() && last_fs.elapsed() >= SETTLE {
            dirty = true;
            let (changes, structure) = watch::changes(root, &batch);
            batch.clear();
            if !changes.is_empty() || structure {
                effects.extend(app.on_changes(&changes, structure));
            }
        }
        while let Ok(msg) = repo.rx.try_recv() {
            app.on_repo(msg);
            dirty = true;
        }
        // "von vorn" offered? A quick local git read, once per visit or change of the file.
        if let Some(path) = app.take_restore_check() {
            app.set_can_restore(restore::can_restore(&course::SystemGit, root, &path));
            dirty = true;
        }
        effects.extend(app.take_effects());
        if !effects.is_empty() {
            dirty = true;
        }
        for fx in std::mem::take(&mut effects) {
            match fx {
                Effect::Quit => return Ok(()),
                Effect::Run(job) => {
                    pool.pending.fetch_add(1, Ordering::SeqCst);
                    if pool.run.send(job).is_err() {
                        pool.pending.fetch_sub(1, Ordering::SeqCst);
                    }
                }
                Effect::RunVariant { job, code } => match pp::variant::prepare(&job, &code, &pp::variant::root()) {
                    Ok(copy) => {
                        pool.pending.fetch_add(1, Ordering::SeqCst);
                        if pool.run.send(copy).is_err() {
                            pool.pending.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    Err(e) => {
                        let problem = Some(format!("Kopie nicht möglich: {e}"));
                        let _ = pool.done_tx.send((job, Outcome { problem, ..Outcome::default() }));
                    }
                },
                Effect::RunSolution { job, code } => match pp::variant::prepare(&job, &code, &pp::variant::root().join("solution")) {
                    Ok(copy) => {
                        pool.pending.fetch_add(1, Ordering::SeqCst);
                        if pool.run.send(copy).is_err() {
                            pool.pending.fetch_sub(1, Ordering::SeqCst);
                        }
                    }
                    // Without the solution's run there is no reference, as before.
                    Err(e) => {
                        let problem = Some(format!("Kopie nicht möglich: {e}"));
                        let _ = pool.done_tx.send((job, Outcome { problem, ..Outcome::default() }));
                    }
                },
                Effect::Prebuild(job) => {
                    let _ = pool.prebuild.send(job);
                }
                Effect::Edit { path, line } => editor::open_file(root, &path, line),
                Effect::Open(path) => editor::open_external(&path),
                Effect::Pull => repo.pull(),
                Effect::Import => {
                    if let Some((exe, out)) = &jobs.import {
                        pp::import::spawn(exe.clone(), out.clone(), None, repo.tx.clone());
                    }
                }
                // Local file work: done here, the answer goes back to the app.
                Effect::Restore { path, example } => {
                    let res = restore::restore(&course::SystemGit, root, &path, &state::home(), &example, unix_now());
                    app.on_restored(res, path);
                }
                Effect::Undo { file, backup } => app.on_undone(restore::undo(&backup, &file)),
            }
        }
    }
}

/// Seconds since 1970, for the backup names.
fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Milliseconds since 1970: the clock of the pulsing dot.
fn unix_millis() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// One wheel notch is a few lines.
fn repeat(key: Option<pp::app::Key>) -> Vec<pp::app::Key> {
    key.into_iter().flat_map(|k| std::iter::repeat_n(k, WHEEL)).collect()
}
