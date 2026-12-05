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
| ← / n | nochmal: comes back after 3 days, then 10, then 30 |
| → / g | gewusst: done |
| Bild↑ / Bild↓ | previous / next example |
| Tab | next file in the folder |
| ↑ ↓ / wheel | scroll the code |
| Strg+E | open the file in VS Code |
| Strg+Backspace, Strg+W, Strg+U | delete word / clear the field |
| F1 | key help |
| Esc | quit (everything is saved) |

Saving a `.c` file in VS Code reruns it at once (and jumps to that example).
Mouse clicks work on the footer actions.

Compiler: `gcc -std=c2x -Wall -Wextra -Wpedantic -g -O0`, the same flags as the
course's `.vscode/run-c.ps1`. Programs are stopped after 5 s.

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

## Development

`cargo test` and `cargo clippy --all-targets -- -D warnings`. Pure logic (catalog order,
compare, diagnostics, schedule, app state machine) is tested with fakes for the
filesystem, the toolchain, the store and the marker; `main.rs` only wires the terminal,
the gcc worker thread and the file watcher.
