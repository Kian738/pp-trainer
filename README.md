# pp — Programmierpraktikum trainer

A terminal trainer for the C examples of the TUM Programmierpraktikum
(`gitlab.lrz.de/ctpr/2026-27`). It shows one example, asks *"Was gibt es aus?"*,
compiles and runs it, and compares the real output with the prediction.

## Use

```
cargo install --path .
pp F:\Coding\Programmierpraktikum
```

Without an argument pp uses the current folder (or its parent, when started inside an
example), else the folder from last time.

Examples come in course order (`04.05a_…`, `04.05b_…`, natural sort). After `git pull`
new folders appear by themselves. Folders without a `.c` file are skipped; folders with
several files (`04.05d_command_chaining`) are walked file by file with Tab.

| Key | What it does |
| --- | --- |
| type | the prediction (optional: thinking is enough) |
| Enter | compile and run · next file · take the suggested grade |
| Enter on a write task | open the editor at the line to write (*Schreiben*); saving runs it and checks against the `// soll:` output |
| ← / n | nochmal: comes back after 3 days, then 10, then 30 |
| → / g | gewusst: done |
| Bild↑ / Bild↓ | previous / next example |
| Strg+L (or `l` on the result) | list of all examples: ↑ ↓ PgUp PgDn Home End, Enter goes, Esc closes |
| Strg+G | pull the new examples of the course repo (`git pull --ff-only`, shown in the header when there are some) |
| Tab | next file in the folder |
| ↑ ↓ / wheel | scroll the task (wheel: the pane under the pointer) |
| Umschalt+↑ ↓, Bild↑ ↓ on result | scroll the result |
| Alt+↑ ↓ | scroll the code |
| Strg+← →, Alt+← → | move by word in the field |
| Strg+E | open the file in VS Code |
| Enter on a gap exercise | open the editor at the gap's line |
| F2 / Umschalt+F2 | open the figure externally / inline figures on or off |
| Strg+Backspace, Strg+W, Strg+U | delete word / clear the field |
| F1 | key help |
| Esc | quit (everything is saved) |

Saving a `.c` file in VS Code reruns it at once (and jumps to that example).
Mouse clicks work on the footer actions.

Compiler: `gcc -std=c2x -Wall -Wextra -Wpedantic -g -O0`, the same flags as the
course's `.vscode/run-c.ps1`. Programs are stopped after 5 s.

Figures are drawn inline in terminals with Sixel, Kitty or iTerm2 graphics (Windows
Terminal 1.22+); elsewhere a line points to F2. Mouse capture is on, so selecting text
needs Shift+drag.

Environment: `PP_CC` (compiler, default gcc), `PP_CONTENT` (content folder, tried first),
`PP_NO_MOUSE=1` (no mouse capture), `PP_TIMING=1` (print the graphics detection time on
exit), `PP_TRAINER_HOME`.

## Files

Nothing is written into the course repo. Everything lives in `%USERPROFILE%\.pp-trainer`
(override with `PP_TRAINER_HOME`):

- `state.json` — cards (grade, next return), the last example and course folder.
- `build/` — the compiled programs.
- `session.json` — the session marker below.

## Session marker (for a companion app)

`session.json` is rewritten on start, on every run and grade, and on quit:

```json
{
  "app": "pp",
  "active": true,
  "started": "2026-12-05T21:10:58+01:00",
  "updated": "2026-12-05T21:14:02+01:00",
  "example": "04.06i_integer_promotion",
  "graded": 3,
  "runs": 6
}
```

Times are RFC 3339 local time. `active: false` means pp was quit cleanly. Treat
`active: true` with `updated` older than ~15 minutes as a session that ended without a
clean quit (terminal closed).

## Content

The task text, the script's own output and its explanation come from the course material, so
they are kept out of git (`/content` is in `.gitignore`). One file per example,
`<example folder>.json` (fields: `label`, `section`, `page`, `task`, `expected`, `explain`,
`figures`; every field is optional), plus the figure PNGs next to it. pp looks in
`%USERPROFILE%\.pp-trainer\content` first, then in `content/` of the repo. An example without
content looks as before. F2 opens the example's figure in the default image viewer.

## Development

`cargo test` and `cargo clippy --all-targets -- -D warnings`. Pure logic (catalog order,
compare, diagnostics, schedule, app state machine) is tested with fakes for the
filesystem, the toolchain, the store and the marker; `main.rs` only wires the terminal,
the gcc worker thread and the file watcher.
