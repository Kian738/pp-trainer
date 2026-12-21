# pp — Programmierpraktikum trainer

A terminal trainer for the C examples of the TUM Programmierpraktikum
(`gitlab.lrz.de/ctpr/2026-27`). It shows one example, asks *"Was gibt es aus?"*,
compiles and runs it, and compares the real output with the prediction.

## Install

1. Download the archive for your system from
   [Releases](https://github.com/Kian738/pp-trainer/releases/latest) and put `pp`
   (`pp.exe` on Windows) somewhere on your `PATH`. For the task texts from the script PDFs
   (see *Content*) also download `pp-import-<system>` (~125 MB, it carries Python) and put
   `pp-import` next to `pp`; practising works without it.
2. pp needs `gcc` and `git`:
   - Windows: [MSYS2](https://www.msys2.org/) (`pacman -S mingw-w64-ucrt-x86_64-gcc`, then add
     `C:\msys64\ucrt64\bin` to `PATH`) and [Git for Windows](https://git-scm.com/download/win).
   - macOS: `xcode-select --install` (clang answers as `gcc`; `PP_CC=gcc-14` for real gcc).
   - Linux: `sudo apt install gcc git` (or your distribution's packages).
3. Start it in a terminal: `pp`. Without a course folder pp offers to clone the course
   repository; with one, pass it: `pp ~/Code/2026-27`.

Or build it yourself: `cargo install --git https://github.com/Kian738/pp-trainer`.

Without an argument pp uses the current folder (or its parent, when started inside an
example), else the folder from last time.

Examples come in course order (`04.05a_…`, `04.05b_…`, natural sort). After `git pull`
new folders appear by themselves. Folders without a `.c` file are skipped; folders with
several files (`04.05d_command_chaining`) are walked file by file with Tab.

pp works like Rustlings: it stays on a finished example until you press *weiter*; saving a
file only runs it again. There are no grades and no return days. *weiter* records the example
by itself: *erledigt* when the result matched (your prediction was exact, or the written
output equals the reference, or there was nothing to check), else *offen*. Order: new
examples in course order, then the open ones; then "Alles durch".

| Key | What it does |
| --- | --- |
| type | the prediction (optional: thinking is enough) |
| Enter | compile and run; on the result: *weiter* |
| → | *weiter* (on the result); in a write task, run the file as it is without a save |
| ← | *nochmal* (on a predict result): same example, new prediction |
| Enter on a write task | open the editor at the line to write (*Schreiben*); saving runs it and checks against the `// soll:` output, else against what the official solution prints; the result shows your code next to the *Musterlösung*; it stays until *weiter* |
| Enter / ← on a question | after your attempt the official answer is shown: Enter *hatte ich*, ← *nicht ganz* |
| Tab / Umschalt+Tab | next / previous file in the folder |
| Bild↑ / Bild↓ | previous / next example |
| ↑ ↓ / wheel | scroll the task (wheel: the pane under the pointer) |
| Umschalt+↑ ↓, Bild↑ ↓ on result | scroll the result |
| Alt+↑ ↓ | scroll the code |
| Strg+L | list of all examples (*neu*, *offen*, *erledigt*): ↑ ↓ PgUp PgDn Home End, Enter goes |
| Strg+R (write tasks) | *von vorn*: put the file back to the course version; his text is kept |
| Strg+Z | take back the last *von vorn* (only on that visit) |
| Strg+← →, Alt+← → | move by word in the field; on a predict result: pick a number of the code (*Zahl ziehen*), `+` `−` change it, Enter runs the example with it, Strg+Z goes back |
| Strg+Backspace, Strg+W, Strg+U | delete word / clear the field |
| Esc | closes the list or the menu; with none open it opens the **menu** |
| Strg+C | quit at once (everything is saved) |

The menu (Esc) holds everything rare, as a letter or a click: `l` list, `e` open the file in
VS Code, `b` / `a` open / next figure, `h` pull the new examples of the course repo
(`git pull --ff-only`, with `· 3 neue` / `· keine neuen`), `r` von vorn, `z` zurückholen, `q`
quit. Letters work only inside the menu, so typing a prediction never triggers anything. pp has
no F-key and no Ctrl+E / Ctrl+G binding: VS Code's terminal swallows several of them (its
`commandsToSkipShell` list), other terminals swallow others, and Esc always arrives.

Saving a `.c` file in VS Code reruns it at once (and jumps to that example).

Mouse: every footer action and every menu row is a button (hover draws it reversed, a click
does what its key does). A click on the file path opens the editor, a click on "Kursrepo: neue
Beispiele" pulls. In the list, hover moves the cursor and a click opens the example; a click
outside the list or the menu closes it.

Compiler: `gcc -std=c2x -Wall -Wextra -Wpedantic -g -O0`, the same flags as the
course's `.vscode/run-c.ps1`. Programs are stopped after 5 s.

Figures are drawn inline in terminals with Sixel, Kitty or iTerm2 graphics (Windows
Terminal 1.22+); elsewhere a line points to the menu (Esc, `b`). Mouse capture is on, so selecting text
needs Shift+drag.

Environment: `PP_CC` (compiler, default gcc), `PP_CONTENT` (content folder, tried first),
`PP_NO_MOUSE=1` (no mouse capture), `PP_TIMING=1` (print the graphics detection time on
exit), `PP_TRAINER_HOME`, `PP_REDUCED_MOTION=1` (the pulsing "wartet" dot stays still; also
still with `NO_COLOR` or `TERM=dumb`).

Updates: once a day pp asks GitHub in the background for the latest release (5 s timeout,
silent offline). A newer one is downloaded for this platform and put in place of `pp`, and of
`pp-import` when it sits next to pp; the next start says "Aktualisiert auf x.y.z" in the footer.
On Windows the running exe is renamed to `pp.exe.old` and removed on the next start. Builds in
a cargo `target` folder and `cargo install` copies are never touched. `PP_NO_UPDATE=1` turns it off.
`pp --version` prints the version.

Task texts from a link: in the setup, paste the link to a `content.zip` (the flat content folder,
e.g. a secret gist's raw link). pp downloads it, unpacks it into the content folder (through a
staging folder; entries with `..` are refused) and keeps the link in `state.json` only. In the
same daily round it asks again with the ETag; new content says "Skript aktualisiert" at the next
start. The screen and errors show the link's host only.

## Files

Nothing is written into the course repo. Everything lives in `%USERPROFILE%\.pp-trainer`
(override with `PP_TRAINER_HOME`):

- `state.json` — cards (seen, last result: done or open), the last example and course folder. Old files with `round` and `due` still load.
- `build/` — the compiled programs.
- `update.json` — the day of the last update check and a just-installed version to announce.
- `content/.remote-etag` — the ETag of the downloaded `content.zip`.
- `backup/<example>/<file>.<unix time>` (`-2`, `-3` … within one second) — the text of a write task before *von vorn* (Strg+R).
- `session.json` — the session marker below.

## Session marker

`session.json` is rewritten on start, on every run and *weiter*, and on quit:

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

## Skript lesen

With `script.md` next to the example files (format: `docs/content-format.md`), the menu (Esc)
has `s` Skript lesen: the whole script, full screen, at the example's section.

- `↑ ↓`, `PgUp` `PgDn`, `Leertaste`, `Pos1` `Ende`, mouse wheel — scroll; drag the scrollbar at the right edge (it snaps to headings)
- `/` — search (Enter, Shift+Enter or `↑ ↓` step through the hits, Esc closes the field)
- `Strg+L` — section list: type to filter, Enter jumps
- click a command in a terminal box — copies it alone (no prompt, no comment)
- `Esc` — back to the example, exactly as it was

## Content

The task text, the script's own output and its explanation come from the course material, so
they are kept out of git (`/content` is in `.gitignore`). One file per example,
`<example folder>.json` (fields: `label`, `section`, `page`, `task`, `expected`, `explain`,
`figures`, `solution`, `answer`; every field is optional, see `docs/content-format.md`), plus the figure PNGs next to it. pp looks in
`%USERPROFILE%\.pp-trainer\content` first, then in `content/` of the repo. An example without
content shows a note that the task is in the PP script on Moodle. The content is not part of
this repository.

To get it: download the PP script from Moodle, Angabe and Lösung (file names as Moodle gives
them, with `Angabe` or `Lösung` and the page range), into Downloads. Then Esc → `i` Skript
importieren: `pp-import`, next to `pp`, reads the PDFs (Downloads, Desktop, Documents and
their direct subfolders) and writes the content folder (`PP_CONTENT`, else
`%USERPROFILE%\.pp-trainer\content`) in about two minutes; the header says when it is done,
and the task texts appear without a restart. Nothing is changed when a task is not found.

On another machine (a server, a second laptop, Linux ARM or Intel Mac, which have no `pp-import`): zip the
content folder (Explorer "In ZIP-Datei komprimieren", `Compress-Archive`, `zip -r`; with or
without the `content` folder inside) and put `content.zip` next to `pp` or into the folder pp
starts in. At start pp unpacks it into the content folder and says so in the footer; the same
zip is taken once, a newer one replaces the files it holds. Only content files (`.json`, `.md`,
images) are taken, by file name, so a zip cannot write anywhere else.

Maintainers: `pp-import` is `tools/pp_import.py` (the same `extract.py` and `solutions.py`),
frozen with `tools/pp-import.spec` (pinned in `tools/pp-import.requirements.txt`; only
PyMuPDF 2.2 with its layout model gives the exact output). It fills `tools/skeleton.json`,
which `tools/skeleton.py` writes from a known-good content folder; rerun it when chapters are
added. The menu's `b` opens the example's figure in the default image viewer.

## Development

`cargo test` and `cargo clippy --all-targets -- -D warnings`. Pure logic (catalog order,
compare, diagnostics, schedule, app state machine) is tested with fakes for the
filesystem, the toolchain, the store and the marker; `main.rs` only wires the terminal,
the gcc worker thread and the file watcher.
