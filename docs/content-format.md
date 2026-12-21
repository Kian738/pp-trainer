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
  - `stdin`: what the example's program reads from standard input (one line; pp adds the
    final line break). Without it, a program that reads input (`scanf`, `getchar`, `fgets`,
    `getc`, `gets`) makes pp ask "Eingabe für das Programm" before each run, prefilled with
    the last input for that example; the input used is shown dimmed above the output. With
    it, the run needs no question. If gcc warns `-Wuninitialized` or `-Wmaybe-uninitialized`,
    a mismatch of the output is not marked wrong: the result says "Wert zufällig (nicht
    initialisiert)".
  - `args`: the command-line arguments the program is run with, a list of strings
    (`["eins", "zwei", "drei"]`); default empty. The import takes them from the book's call
    (`$ ./p eins zwei drei`, 09.04).

The import fills `args`, `stdin` and `expected` from the book's last run of the program
(`runinputs.py`, in `newexamples.py --after-solutions`): the call gives `args`; the text typed
after a prompt the program prints (`a: 0`) gives `stdin`, all inputs of the run joined by
spaces; the run's output without that typed text gives `expected` (left `{}` when it shows an
address). `stdin` is left out where the line breaks of the input matter: `fgets`, `gets`,
`getchar`, `getc`, `%[`, a bare `"%c"` or a width (`%5s`, the scanf buffer examples 06.05f-h),
and where a typed input has a space. Without a run in the script both stay empty.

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

## New chapters
`extract.py` only fills existing JSONs; the pages of a new script PDF would land in the last
example's `explain`. Before the Lösung step above, add their examples:

```
uv run --no-project python -I tools/newexamples.py --pdfs <folder> --course <course repo>
```

It writes one JSON per labelled listing from the last known example on (id = the course folder,
label prefix from the section number, `expected` = the last `./p` output of the explanation;
programs that read input or take arguments keep `{}`), renames an example named by its key alone
once the course has its folder, then runs `extract.py`. Afterwards run the Lösung step,
`newexamples.py --after-solutions --content content --pdfs <folder>` (clears `expected` where
only the solution reads input, then sets `args`, `stdin` and `expected` from the book's run, see
`args` above) and `tools/skeleton.py`, so `pp-import` builds the new examples too.

A listing broken over a page goes on as one listing when its line numbers go on (08.01b:
1–13 on p. 238, 14– on p. 239). A program printed as several listings, one per function
(09.05a), gets the whole file as `solution`: the first listing, the function listings of the
explanation up to `main`, and `#include <stdio.h>` in front when the first has no include.

## What goes where
- `task`: from the start of the example's section (or from the end of the previous example
  when it is in the same section) up to this example's own listing. The listing itself is
  not part of `task` (the code panel shows the real file). The terminal boxes that only open
  the folder (`cd …`, `code p.c`) stay in `task`.
- `explain`: from the end of the own listing up to the next example's text. The terminal box
  that compiles and runs the program and shows its output is the answer, so it is in `explain`,
  never in `task`; `explain` is shown only after a run.
  A heading after the previous example's last run starts the next task (`### Mehrdimensionale
  Arrays` before 09.03e), and so does the text after a figure that closes an explanation,
  unless the text before the figure announces it ("Nachfolgende Abbildung …").
  The example's own question before its listing starts its task even when the book's run
  comes between them (08.02b: "b) Erweitern Sie …", the run, then the listing); that run is
  the specification and stays in `task`.
  A question with the example's own letter right after its listing belongs to its `task`, and so
  does prose between the listing and that question (08.02a: "Für die Auswahlkonstanten …",
  then "a) Führen Sie das obige Program … aus") when the next example has its own question
  or heading after it; otherwise the question is the next example's, misnumbered (04.05d).
- `before`: the text between the previous example and `task` (often a whole earlier chapter).
  The task panel shows one line for it; a click opens the reader there.

## Inline marks (prose, bullets, footnotes)
Bold, italic and code of the PDF survive as a Markdown subset inside one line of prose, a
bullet or a footnote. Headings, tables, listings and terminal boxes carry none.

| Text | Meaning |
|---|---|
| `**x**` | bold |
| `*x*` | italic |
| `***x***` | bold and italic |
| `` `x` `` | code (the PDF's Menlo font); literal inside, coloured like a listing |
| `\*`, `` \` `` | a literal star or backtick; no other backslash is an escape |

Marks nest (`**a *b* c**`). A mark never crosses a paragraph. The reader follows
CommonMark's flanking rules so C in prose is never read as emphasis: a `*` opens only
before a non-space and not right after a letter or digit, and closes only after a
non-space and not right before a letter or digit, with a run of the same length. So
`*p`, `a * b`, `x*y*z` and `5*3 und 4*2` stay literal; an unmatched mark is plain text.

`extract.py` decides per span from the PDF font: bold = "Bold" in the font name; italic =
italic flag or "Italic"/"Oblique" in the name (the figure and maths fonts excluded); code =
Menlo, Courier or Mono. It merges adjacent spans of one style, keeps spaces outside the marks,
and writes the mark only where the reader will take it as one: no mark inside a word (the
reader does not parse intraword emphasis) and no two marks that touch. Literal `*` and
backticks in prose are escaped.

An explicit code mark wins over the reader's own guess of what looks like code
(`inline.rs`); the guess still runs in text without a code mark. Text without any `*` or
backtick renders exactly as before. Tables show their cells unmarked (the marks are
stripped), so a column width never counts a mark. `markup::plain` returns a text without
marks (for search and copy).
