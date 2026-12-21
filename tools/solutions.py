"""Add the official solutions to the content: `solution` and `answer` per example.

The script comes twice: as "Angabe" (the tasks, with gaps) and as "Lösung" (the same pages with
the gaps filled and the written answers added). Run `extract.py` on the Angabe into the real
content folder and on the Lösung (`--kind Lösung`) into a scratch folder, then this script:

- `solution`: the example's own listing (`@ex`) as the Lösung has it, when it differs from the
  Angabe's: the complete program, to build and compare with.
  A listing that is one function of a file split over several listings gets the other
  functions and main from the explanation (`whole_program`).
- `answer`: the blocks the Lösung adds to or changes in the example's `task` and `explain`
  (written answers, filled code boxes), as markup in the content format.

Usage: uv run --no-project python -I tools/solutions.py --content content --loesung <scratch>
"""

import argparse
import difflib
import glob
import json
import os
import re
import sys


# The Lösung's own slips, checked against the course repo: id -> (wrong, right) in its listing.
SOLUTION_ERRATA = {
    # 05.04e/f print the size of `a`; the Lösung copied sizeof(float) into the double example too.
    "05.04e": [("sizeof(float) * 8", "sizeof(a) * 8")],
    "05.04f": [("sizeof(float) * 8", "sizeof(a) * 8")],
}


def fix_solution(ex_id, text):
    for key, pairs in SOLUTION_ERRATA.items():
        if ex_id == key or ex_id.startswith(key + "_"):
            for wrong, right in pairs:
                text = text.replace(wrong, right)
    return text


FUNC = re.compile(r"^[A-Za-z_][\w \t*]*\b\w+\s*\([^;{}]*\)\s*$")


def whole_program(sol, explain):
    """A listing that is only one function of the file (09.05a: read_vector; scale_vector,
    print_vector and main follow as further listings) becomes the whole program: the function
    listings of the Lösung's explanation after it, in order, up to main, and <stdio.h> in front.
    Anything else is returned as it is."""
    if not sol or re.search(r"\bmain\s*\(", sol) or not FUNC.match(sol.split("\n", 1)[0]):
        return sol
    parts = [sol.rstrip("\n")]
    for b in blocks(explain):
        lines = b.split("\n")
        if not lines[0].startswith("```c") or len(lines) < 3 or not FUNC.match(lines[1]):
            continue
        parts.append("\n".join(lines[1:-1]).rstrip("\n"))
        if re.search(r"\bmain\s*\(", lines[1]):
            break
    if not re.search(r"\bmain\s*\(", parts[-1].split("\n", 1)[0]):
        return sol
    head = "" if "#include" in sol else "#include <stdio.h>\n\n"
    return head + "\n\n".join(parts) + "\n"


def blocks(text):
    """Markup as blocks: a fenced listing or a table is one block, prose ends at a blank line.
    `@page` markers are dropped (the two PDFs break pages alike, but they are not content)."""
    out, cur, fence = [], [], False
    for ln in (text or "").split("\n"):
        if fence:
            cur.append(ln)
            if ln.startswith("```"):
                out.append("\n".join(cur))
                cur, fence = [], False
            continue
        if ln.startswith("```"):
            if cur:
                out.append("\n".join(cur))
            cur, fence = [ln], True
        elif not ln.strip() or ln.startswith("@page "):
            if cur:
                out.append("\n".join(cur))
            cur = []
        else:
            cur.append(ln)
    if cur:
        out.append("\n".join(cur))
    return out


def norm(b):
    """A block for comparison: inline marks (**, *, `) and their escapes do not count."""
    b = re.sub(r"\\([*`])|[*`]", lambda m: m.group(1) or "", b)
    return re.sub(r"\s+", " ", b).strip()


def added(old, new):
    """The blocks of `new` that `old` does not have (inserted or replaced), in order."""
    a, b = blocks(old), blocks(new)
    sm = difflib.SequenceMatcher(a=[norm(x) for x in a], b=[norm(x) for x in b], autojunk=False)
    return [x for op, _, _, j1, j2 in sm.get_opcodes() if op in ("insert", "replace") for x in b[j1:j2]]


def listings(script):
    """`@ex id` -> the listing right after it (its code, no fence)."""
    res, lines = {}, script.split("\n")
    for i, ln in enumerate(lines):
        m = re.match(r"^@ex (\S+)$", ln)
        if m and i + 1 < len(lines) and lines[i + 1].startswith("```"):
            j = i + 2
            while j < len(lines) and not lines[j].startswith("```"):
                j += 1
            res[m.group(1)] = "\n".join(lines[i + 2:j]) + "\n"
    return res


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    ap = argparse.ArgumentParser()
    here = os.path.dirname(os.path.abspath(__file__))
    ap.add_argument("--content", default=os.path.join(here, "..", "content"))
    ap.add_argument("--loesung", required=True)
    ap.add_argument("--no-write", action="store_true")
    a = ap.parse_args()
    read = lambda p: open(p, encoding="utf-8").read()
    old_l = listings(read(os.path.join(a.content, "script.md")))
    new_l = listings(read(os.path.join(a.loesung, "script.md")))
    n_sol = n_ans = 0
    for f in sorted(glob.glob(os.path.join(a.content, "*.json"))):
        d = json.load(open(f, encoding="utf-8"))
        g = os.path.join(a.loesung, os.path.basename(f))
        if not os.path.exists(g):
            continue
        e = json.load(open(g, encoding="utf-8"))
        i = d["id"]
        sol = new_l.get(i) if new_l.get(i) is not None and norm(new_l[i]) != norm(old_l.get(i, "")) else None
        sol = whole_program(fix_solution(i, sol), e.get("explain")) if sol else sol
        ans = added(d.get("task"), e.get("task")) + added(d.get("explain"), e.get("explain"))
        for k, v in (("solution", sol), ("answer", "\n\n".join(ans) if ans else None)):
            if v:
                d[k] = v
            else:
                d.pop(k, None)
        n_sol += bool(sol)
        n_ans += bool(ans)
        print(f"{i:45} {'S' if sol else '-'} {len(ans)}")
        if not a.no_write:
            with open(f, "w", encoding="utf-8", newline="\n") as fh:
                json.dump(d, fh, ensure_ascii=False, indent=2)
                fh.write("\n")
    print(f"solutions: {n_sol}, answers: {n_ans}")


if __name__ == "__main__":
    main()
