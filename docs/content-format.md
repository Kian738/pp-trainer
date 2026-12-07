# Content format: script text with markup

The course script is copyrighted course material, so everything below lives in the
gitignored `content/` folder (never in git). This file only describes the format.

## Files
- `content/script.md`: the whole script once, in course order, each printed page once (the
  later PDF wins where two PDFs overlap). The reader mode shows this file.
- `content/<example folder>.json`: one per example, as before (`id`, `label`, `section`,
  `page`, `task`, `expected`, `explain`, `figures`), plus the new optional fields:
  - `before`: `{ "from": "3.3", "to": "4.4", "line": 120 }`: script text between the previous
    example and this example's task exists (sections `from`..`to`). `line` is the 0-based
    line in `script.md` where it starts. Absent when the task follows the previous example directly.
  - `line`: the 0-based line in `script.md` where this example's `task` starts.
  - `solution`: the official solution's listing of the example (from the Lösung PDF), only
    where it differs from the Angabe's listing. For a write task of one file, pp runs it in a
    copy of the folder after his own run; its output is the reference where no `// soll:`
    comment and no script output says what the program must print, and the result shows a
    line diff of his code against it (comments and whitespace ignored).
  - `answer`: the text the Lösung PDF adds to the example (markup). Shown below the
    explanation after his attempt; for a question without code to write he then grades
    himself (Enter *hatte ich*, ← *nicht ganz*).

Every new field is optional. Old content files without markup still render as plain text.

## Markup (in `script.md`, `task` and `explain`)
Line-based. A block ends at a blank line or at the start of another block.

| Line | Meaning |
|---|---|
| `# 4 Funktionen` | chapter heading (number, title) |
| `## 4.5 Die Haupt-Funktion main` | section heading (also `## 4.5.1 …`) |
| `### Aufruf mit Parameter` | unnumbered subheading (bold in the PDF) |
| `@page 83` | printed page 83 starts here; never shown |
| `@ex 04.05a_main` | this example's own listing sits here (script.md only) |
| `@fig 04.05a_main-1.png Bildunterschrift` | a figure from the example's `figures` |
| ```` ```c ```` … ```` ``` ```` | C listing; line numbers stripped, indentation kept |
| ```` ```sh ```` … ```` ``` ```` | terminal box; line numbers and `⏎` stripped |
| `\| a \| b \|` + `\|---\|---\|` | table (GitHub pipe table, first row is the header) |
| `• text` | bullet item, one line per item |
| other lines | prose; consecutive lines join into one paragraph |

Terminal lines keep their text: `ab12cde@linux00:~/Code/04.05a_main$ clang -o p p.c  # übersetzen`.
The renderer splits a line into prompt (up to and including the first `$ ` after `user@host:path`),
command, and a trailing comment (` # …`). A line without a prompt is program output.
The copied text of a line is the command alone.

## Solutions
The Lösung PDFs are the Angabe PDFs with the solutions filled in. They are extracted the same
way into a scratch folder, then compared block by block with the Angabe:

```
uv run --no-project python -I tools/extract.py --pdfs <folder> --kind Lösung --content <scratch>
uv run --no-project python -I tools/solutions.py --content content --loesung <scratch>
```

`solutions.py` writes `solution` and `answer` into the existing content files (`--no-write`
only reports). Nothing of the Angabe text is changed.

## What goes where
- `task`: from the start of the example's section (or from the end of the previous example
  when it is in the same section) up to this example's own listing. The listing itself is
  not part of `task` (the code panel shows the real file). The terminal boxes that only open
  the folder (`cd …`, `code p.c`) stay in `task`.
- `explain`: from the end of the own listing up to the next example's text. The terminal box
  that compiles and runs the program and shows its output is the answer, so it is in `explain`,
  never in `task`; `explain` is shown only after a run.
- `before`: the text between the previous example and `task` (often a whole earlier chapter).
  The task panel shows one line for it; a click opens the reader there.
