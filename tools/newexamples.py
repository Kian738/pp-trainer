#!/usr/bin/env python3
"""Add the examples of new script pages to content/: one JSON per labelled listing that has none.

Run: uv run --no-project --with-requirements tools/pp-import.requirements.txt python -I tools/newexamples.py
         --pdfs <folder> [--content content] [--course <course repo>] [--no-write]

extract.py only rewrites existing JSONs, so a new script PDF would end up in the last example's
explanation. This tool finds every listing with a margin label ("06.02 a)") from the page of the
last existing example on, writes its JSON (`id label section page task expected explain figures`),
runs extract.py on the Angabe PDFs and then fills `expected` of the new examples from their
explanation. Afterwards run the Lösung step (docs/content-format.md), this tool again with
--after-solutions, and tools/skeleton.py.

- id: the course folder that starts with the key ("06.02a_funktionsdeklaration"), else the key;
  an existing example named by its key alone is renamed once the course has its folder.
- label prefix: the section number wins over a misprinted label ("04.07 o)" in section 7.4).
- section: the last numbered section heading before the listing ("6.2 Funktionen ...").
- expected: the output of the last `./p` run in the explanation (none when it prints an address),
  else the compiler's output, else {}.
  Examples that read input (scanf, getchar, fgets, ... in the course file or the listing) keep {}:
  their transcript shows the typed input, which the program itself never prints. So do examples
  that take command-line arguments (argv): pp runs ./p without any.
"""
import argparse
import glob
import json
import os
import re
import sys
import unicodedata

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract  # noqa: E402

KEY = re.compile(r"^(\d{2})\.(\d{2})([a-z])$")


def report_dict():
    return {"margin_other": [], "stray_fig": {}, "dropped_figs": [], "render": [], "crosspage": [], "label_dup": [],
            "label_nobox": [], "label_fixed": [], "sec_heading_missing": []}


def load_content(content):
    """-> (key -> data, highest page of an existing example)"""
    known = {}
    for f in glob.glob(os.path.join(content, "*.json")):
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        m = re.match(r"^(\d{2}\.\d{2})\s*([a-z])\)$", d["label"])
        known[m.group(1) + m.group(2)] = d
    return known, max((d["page"] for d in known.values()), default=0)


def section_key(num, key):
    """The key with the section's number in front: "04.07o" in section 7.4 is 07.04o."""
    parts = num.split(".") if num else []
    if len(parts) != 2:
        return key
    return f"{int(parts[0]):02d}.{int(parts[1]):02d}{key[-1]}"


def course_ids(course):
    if not course or not os.path.isdir(course):
        return {}
    out = {}
    for n in os.listdir(course):
        n = unicodedata.normalize("NFC", n)
        m = re.match(r"^(\d{2}\.\d{2}[a-z])(_|$)", n)
        if m and os.path.isdir(os.path.join(course, n)):
            out[m.group(1)] = n
    return out


def find_new(blocks, voc, known, last_page):
    """Labelled listings from `last_page` on whose key has no JSON, in script order. The last
    page counts too: a script part can end in the middle of it (08.01b after 08.01a on p. 238)."""
    h1 = h2 = None
    new, fixed = [], []
    for b in blocks:
        if b["k"] == "h1":
            h1, h2 = extract.join_lines(b["raw"], voc), None
        elif b["k"] == "h2":
            h2 = extract.join_lines(b["raw"], voc)
        elif b["k"] == "box" and b["ex"] and b["printed"] >= last_page and b["ex"] not in known:
            section = h2 or h1 or ""
            key = section_key(extract.sec_num(section), b["ex"])
            if key != b["ex"]:
                fixed.append((b["ex"], key, b["printed"]))
            if key in known or any(n["key"] == key for n in new):
                continue
            listing = "\n".join(b["box"].get("lines") or [])
            new.append({"key": key, "page": b["printed"], "section": section, "listing": listing})
    return new, fixed


def adopt_course_ids(content, known, names):
    """An example named by its key only ("08.01a": no course folder yet) takes the folder's name
    once the course has it. -> [(old, new)]"""
    done = []
    for key, d in sorted(known.items()):
        cid = names.get(key)
        if d["id"] != key or not cid or cid == key:
            continue
        old = os.path.join(content, key + ".json")
        d["id"] = cid
        with open(os.path.join(content, cid + ".json"), "w", encoding="utf-8", newline="\n") as fh:
            json.dump(d, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        os.remove(old)
        done.append((key, cid))
    return done


def stub(ex, cid):
    m = KEY.match(ex["key"])
    return {"id": cid, "label": f"{m.group(1)}.{m.group(2)} {m.group(3)})", "section": ex["section"],
            "page": ex["page"], "task": "", "expected": {}, "explain": "", "figures": []}


BARE_PROMPT = re.compile(r"^[\w.\-]+@[\w.\-~]+:\S*$")


def prog_runs(text, cmd):
    """Outputs of the terminal commands that match `cmd` (a regex on the command after the prompt)."""
    outs, cur, in_sh = [], None, False
    for line in text.split("\n"):
        if line.startswith("```sh"):
            in_sh = True
            continue
        if line.startswith("```"):
            in_sh = False
            if cur is not None:
                outs.append(cur)
            cur = None
            continue
        if not in_sh:
            continue
        m = extract.PROMPT.match(line)
        if not m and BARE_PROMPT.match(line):
            # the last prompt of a transcript, printed without its `$` (08.03c): not output
            if cur is not None:
                outs.append(cur)
            cur = None
            continue
        if m:
            if cur is not None:
                outs.append(cur)
            cur = [] if re.search(cmd, line[m.end():]) else None
        elif cur is not None:
            cur.append(re.sub(r"\s{2}#.*$", "", line).rstrip())
    if cur is not None:
        outs.append(cur)
    return ["\n".join(o).rstrip() for o in outs]


# an address has 8+ significant hex digits; "0x0000007b" is a formatted number (04.06v)
ADDRESS = re.compile(r"0x[1-9a-fA-F][0-9a-fA-F]{7,}")


def expected_of(explain):
    runs = prog_runs(explain, r"^\s*\./p(\s|$)")
    if runs:
        # an address differs on every run and machine: no fixed output to compare
        return {} if ADDRESS.search(runs[-1]) else {"p.c": runs[-1]}
    comp = [o for o in prog_runs(explain, r"\bp\.c\b") if o.strip()]
    return {"p.c": comp[-1]} if comp else {}


READS = re.compile(r"\b(scanf|getchar|fgets|getc|gets)\s*\(")
ARGS = re.compile(r"\bargv\b")


def input_kind(course, cid, listing):
    """Why the transcript is no expected output: "reads input" (its typed input shows in the
    transcript), "takes arguments" (pp runs ./p without any), else None."""
    path = os.path.join(course, cid, "p.c") if course else None
    code = listing
    if path and os.path.isfile(path):
        with open(path, encoding="utf-8", errors="replace") as fh:
            code += "\n" + fh.read()
    if ARGS.search(code):
        return "takes arguments"
    return "reads input" if READS.search(code) else None


def drop_input_expected(content):
    """After solutions.py: a write task whose template has no input but whose solution reads
    input or arguments (08.04b) has no fixed output either. -> [(id, why)]"""
    done = []
    for f in sorted(glob.glob(os.path.join(content, "*.json"))):
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        why = d.get("expected") and d.get("solution") and input_kind(None, d["id"], d["solution"])
        if not why:
            continue
        d["expected"] = {}
        with open(f, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(d, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        done.append((d["id"], why))
    return done


PROMPT = re.compile(r'printf\s*\(\s*"((?:[^"\\%]|\\.)*? )"')


def reads_in_loop(code):
    """A read call inside a do/while/for body: the program asks until a certain answer."""
    depth, loops = 0, []
    for m in re.finditer(r"\b(do|while|for)\b[^;{]*\{|\{|\}|" + READS.pattern, code):
        t = m.group(0)
        if t.endswith("{"):
            depth += 1
            if m.group(1):
                loops.append(depth)
        elif t == "}":
            if loops and loops[-1] == depth:
                loops.pop()
            depth -= 1
        elif loops:
            return True
    return False


def stdin_of(code, explain):
    """What the book types into its first run, as one line: the text after each prompt the
    program prints ("Nochmal ausgeben? (j/n): j"). Only for a program that reads in a loop
    (08.04b): with no answer that ends the loop it runs until pp stops it, and his own
    input is not the point there. None otherwise."""
    if not reads_in_loop(code):
        return None
    prompts = [p for p in PROMPT.findall(code) if p.strip()]
    runs = re.split(r"\$ \./\S+[^\n]*\n", explain or "")
    if len(runs) < 2:
        return None
    typed = []
    for ln in re.split(r"\n[^\n]*\$ |\n```", runs[1])[0].split("\n"):
        p = next((p for p in prompts if ln.startswith(p) and len(ln) > len(p)), None)
        if p:
            typed.append(ln[len(p):])
    return " ".join(typed) or None


def set_stdin(content):
    """After solutions.py: `stdin` from the book's run where stdin_of gives one. -> [(id, stdin)]"""
    done = []
    for f in sorted(glob.glob(os.path.join(content, "*.json"))):
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        s = d.get("stdin") is None and stdin_of(d.get("solution") or "", d.get("explain"))
        if not s:
            continue
        d["stdin"] = s
        with open(f, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(d, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        done.append((d["id"], s))
    return done


def run_extract(pdfs, content):
    old = sys.argv
    sys.argv = ["extract.py", "--pdfs", pdfs, "--content", content, "--kind", "Angabe"]
    try:
        extract.main()
    finally:
        sys.argv = old


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser()
    ap.add_argument("--pdfs", required=True)
    ap.add_argument("--content", default=os.path.join(here, "..", "content"))
    ap.add_argument("--course", help="the course repository, for the folder names (ids)")
    ap.add_argument("--no-write", action="store_true")
    ap.add_argument("--after-solutions", action="store_true",
                    help="only clear `expected` where the solution reads input or arguments, set `stdin`")
    a = ap.parse_args()
    if a.after_solutions:
        for cid, why in drop_input_expected(a.content):
            print(f"{cid}: solution {why}, expected cleared", file=sys.stderr)
        for cid, s in set_stdin(a.content):
            print(f"{cid}: stdin {s!r}", file=sys.stderr)
        return
    known, last_page = load_content(a.content)
    figs = {}
    for d in known.values():
        for fg in d.get("figures") or []:
            figs.setdefault(fg["page"], []).append(fg)
    pdfpages, _ = extract.load_pdfs(a.pdfs, "Angabe")
    report = report_dict()
    pages = [extract.parse_page(pn, *pdfpages[pn], figs.get(pn, []), report) for pn in sorted(pdfpages)]
    voc = extract.build_vocab(pages, [d.get(k, "") for d in known.values() for k in ("task", "explain")])
    new, fixed = find_new(extract.assemble(pages, voc, report), voc, known, last_page)
    names = course_ids(a.course)
    log = sys.stderr
    if not a.no_write:
        for old, cid in adopt_course_ids(a.content, known, names):
            print(f"renamed {old} -> {cid} (course folder)", file=log)
    for old, key, pn in fixed:
        print(f"label {old} on page {pn} read as {key} (section number)", file=log)
    for ex in new:
        ex["id"] = names.get(ex["key"], ex["key"])
        print(f"new {ex['id']} (page {ex['page']}, {ex['section']})", file=log)
    if a.no_write or not new:
        return
    for ex in new:
        with open(os.path.join(a.content, ex["id"] + ".json"), "w", encoding="utf-8", newline="\n") as fh:
            json.dump(stub(ex, ex["id"]), fh, ensure_ascii=False, indent=2)
            fh.write("\n")
    run_extract(a.pdfs, a.content)
    for ex in new:
        path = os.path.join(a.content, ex["id"] + ".json")
        with open(path, encoding="utf-8") as fh:
            d = json.load(fh)
        why = input_kind(a.course, ex["id"], ex["listing"])
        if why:
            print(f"{ex['id']}: {why}, expected left empty", file=log)
        else:
            d["expected"] = expected_of(d.get("explain", ""))
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(d, fh, ensure_ascii=False, indent=2)
            fh.write("\n")


if __name__ == "__main__":
    main()
