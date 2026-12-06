"""Give every content/*.json the name of its course folder.

The script only prints a short key ("05.07b") or a garbled one ("106d_const_global") when the
course folder did not exist yet; pp looks content up by the folder name
("05.07b_implicit_cast_short"), so such a file is never found and the task shows no text.
Each JSON's `label` ("05.07 b)") names its key; the one course folder starting with that key
plus "_" is its name. Renames the file and its `id`, and lists course folders with no content.

Usage: uv run --no-project python -I tools/rekey.py --course <course repo> [--content <dir>] [--dry-run]
"""

import argparse
import glob
import json
import os
import re
import sys


def key_of(label):
    m = re.match(r"^(\d{2}\.\d{2})\s*([a-z])\)$", label or "")
    return m and m.group(1) + m.group(2)


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser()
    ap.add_argument("--course", required=True)
    ap.add_argument("--content", default=os.path.join(here, "..", "content"))
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    folders = sorted(d for d in os.listdir(a.course) if re.match(r"^\d{2}\.\d{2}[a-z]_", d)
                     and os.path.isdir(os.path.join(a.course, d)))
    have = set()
    problems = 0
    for path in sorted(glob.glob(os.path.join(a.content, "*.json"))):
        with open(path, encoding="utf-8") as fh:
            d = json.load(fh)
        if d.get("id") in folders:
            have.add(d["id"])
            continue
        key = key_of(d.get("label"))
        match = [f for f in folders if key and f.startswith(key + "_")]
        if len(match) != 1:
            print(f"keep {os.path.basename(path)}: label {d.get('label')!r} matches {match or 'no folder'}")
            continue
        new = match[0]
        target = os.path.join(a.content, new + ".json")
        if os.path.exists(target):
            print(f"CONFLICT {os.path.basename(path)} -> {new}.json exists")
            problems += 1
            continue
        print(f"{os.path.basename(path)} -> {new}.json")
        have.add(new)
        if not a.dry_run:
            d["id"] = new
            with open(target, "w", encoding="utf-8", newline="\n") as fh:
                json.dump(d, fh, ensure_ascii=False, indent=2)
                fh.write("\n")
            os.remove(path)
    missing = [f for f in folders if f not in have]
    print("course folders without content:", " ".join(missing) or "none")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
