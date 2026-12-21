"""What the book feeds its program run: `args` from the call (`$ ./p eins zwei drei`, 09.04),
`stdin` from what it types after a prompt (`a: 0`, 08.01b), and `expected` from that run's
output once the typed input is taken out. Runs after solutions.py (--after-solutions).
"""

import glob
import json
import os
import re
import shlex

import extract

READS = re.compile(r"\b(scanf|getchar|fgets|getc|gets)\s*\(")
ARGS = re.compile(r"\bargv\b")
# Input where the line breaks count, so one line joined with spaces would lie: a line read
# whole, a `%c` that also takes the line break, a width that leaves the rest in the buffer
# (the scanf buffer examples 06.05f-h are about exactly that).
LINE_READS = re.compile(r'\b(fgets|gets|getchar|getc)\s*\(|%\d*\[|"%c|%\d+[a-z]')
BARE_PROMPT = re.compile(r"^[\w.\-]+@[\w.\-~]+:\S*$")
# an address has 8+ significant hex digits; "0x0000007b" is a formatted number (04.06v)
ADDRESS = re.compile(r"0x[1-9a-fA-F][0-9a-fA-F]{7,}")
CALL = re.compile(r"^\./p(?:\s+(.*))?$")
FORMAT = re.compile(r"%[-+ #0]*\d*(?:\.\d+)?(?:hh|h|ll|l|z)?[a-zA-Z]")


def runs(text):
    """The program runs in the terminal boxes of `text`: [(arguments, output lines)]."""
    res, cur, fence = [], None, False
    for line in (text or "").split("\n"):
        if line.startswith("```"):
            if cur is not None:
                res.append(cur)
            cur, fence = None, not fence
            continue
        if not fence:
            continue
        m = extract.PROMPT.match(line)
        cmd = line[m.end():] if m else (line[2:] if line.startswith("$ ") or line == "$" else None)
        if cmd is None and BARE_PROMPT.match(line):
            cmd = ""
        if cmd is not None:
            if cur is not None:
                res.append(cur)
            c = CALL.match(re.sub(r"\s{2,}#.*$", "", cmd).strip())
            cur = (shlex.split(c.group(1) or ""), []) if c else None
        elif cur is not None:
            cur[1].append(line.rstrip())
    if cur is not None:
        res.append(cur)
    return [(a, out) for a, out in res]


def prompts(code):
    """What the program prints right before it reads: the last line of each printf format,
    as a regex (a conversion matches anything): `"x: "`, `"\\n...\\nAuswahl: "`, `"v%d: "`."""
    res = []
    for m in re.finditer(r'printf\s*\(\s*((?:"(?:[^"\\]|\\.)*"\s*)+)', code):
        fmt = "".join(re.findall(r'"((?:[^"\\]|\\.)*)"', m.group(1)))
        last = fmt.split("\\n")[-1]
        if last.strip() and last.endswith(" "):
            parts = FORMAT.split(last)
            res.append(re.compile("^" + ".*?".join(re.escape(p) for p in parts)))
    return res


def typed(code, out):
    """([typed input], stdout) of one run: the text after each prompt is what was typed; without it
    and its line break the lines are what the program printed. None when nothing was typed."""
    ps, inputs, printed = prompts(code), [], ""
    for i, ln in enumerate(out):
        m = next((m for p in ps if (m := p.match(ln)) and ln[m.end():].strip()), None)
        if m:
            inputs.append(ln[m.end():].strip())
            printed += ln[:m.end()]
        else:
            printed += ln + ("\n" if i < len(out) - 1 else "")
    return (inputs, printed.rstrip()) if inputs else None


def run_inputs(code, text):
    """{"args": [...], "stdin": "...", "expected": {...}} from the book's last run of `code`
    in `text` (the example's task and explanation); only the keys it can tell."""
    rs = runs(text)
    if not rs or not code:
        return {}
    args, out = rs[-1]
    res = {}
    if ARGS.search(code) and args:
        res["args"] = args
    printed = "\n".join(out).rstrip()
    if READS.search(code):
        t = typed(code, out)
        if not t or LINE_READS.search(code) or any(" " in x for x in t[0]):
            return res if "args" in res else {}
        res["stdin"], printed = " ".join(t[0]), t[1]
    if res and printed and not ADDRESS.search(printed):
        res["expected"] = {"p.c": printed}
    return res


def apply(content, listings):
    """Set args/stdin/expected in every example where run_inputs finds them. -> [(id, fields)]"""
    done = []
    for f in sorted(glob.glob(os.path.join(content, "*.json"))):
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        # the run may show either program; a buffer-sensitive read in either one counts
        code = d.get("solution") or listings.get(d["id"], "")
        if d.get("solution") and LINE_READS.search(listings.get(d["id"], "")):
            continue
        new = run_inputs(code, (d.get("task") or "") + "\n\n" + (d.get("explain") or ""))
        if not new or all(d.get(k) == v for k, v in new.items()):
            continue
        d.update(new)
        with open(f, "w", encoding="utf-8", newline="\n") as fh:
            json.dump(d, fh, ensure_ascii=False, indent=2)
            fh.write("\n")
        done.append((d["id"], new))
    return done
