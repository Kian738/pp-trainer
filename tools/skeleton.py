#!/usr/bin/env python3
"""Write tools/skeleton.json from a finished content/ folder: what pp_import.py needs besides the PDFs.

Run: uv run --with pymupdf==2.2 python tools/skeleton.py --pdfs DIR [--content DIR] [--out FILE]

extract.py rewrites only `task`, `explain`, `line`, `before` of existing JSONs and solutions.py
only `solution`, `answer`. The skeleton is every JSON with those values blanked (keys kept in
place, so the rewritten files keep their key order) plus `vocab`: the words of the old texts
that extract.py's hyphen joining would otherwise miss. With it, pp_import.py rebuilds content/
byte for byte.
"""
import argparse
import glob
import json
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract  # noqa: E402

BLANK = {"task": "", "explain": "", "line": 0, "before": None, "solution": None, "answer": None}


def page_vocab(pdfs, kind, figs_by_page):
    pdfpages, _ = extract.load_pdfs(pdfs, kind)
    report = {"margin_other": [], "stray_fig": {}, "dropped_figs": [], "render": [], "crosspage": [], "label_dup": [],
              "label_nobox": [], "label_fixed": [], "sec_heading_missing": []}
    pages = [extract.parse_page(pn, *pdfpages[pn], figs_by_page.get(pn, []), report) for pn in sorted(pdfpages)]
    return extract.build_vocab(pages, [])


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    ap = argparse.ArgumentParser()
    ap.add_argument("--pdfs", required=True)
    ap.add_argument("--content", default=os.path.join(here, "..", "content"))
    ap.add_argument("--out", default=os.path.join(here, "skeleton.json"))
    a = ap.parse_args()
    examples, old = [], []
    figs_by_page = {}
    for f in sorted(glob.glob(os.path.join(a.content, "*.json"))):
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        old += [d.get("task", ""), d.get("explain", "")]
        for fg in d.get("figures") or []:
            figs_by_page.setdefault(fg["page"], []).append(fg)
        examples.append({"file": os.path.basename(f), "data": {k: BLANK.get(k, v) for k, v in d.items()}})
    words = extract.build_vocab([], old)
    # vocab = P_kind | old for both kinds, so (old - (P_A & P_L)) gives the same set.
    both = page_vocab(a.pdfs, "Angabe", figs_by_page) & page_vocab(a.pdfs, "Lösung", figs_by_page)
    with open(os.path.join(a.content, "script.md"), encoding="utf-8") as fh:
        pages = [int(m) for m in re.findall(r"^@page (\d+)$", fh.read(), re.M)]
    skel = {"pages": [min(pages), max(pages)], "examples": examples, "vocab": sorted(words - both)}
    with open(a.out, "w", encoding="utf-8", newline="\n") as fh:
        json.dump(skel, fh, ensure_ascii=False, indent=1)
        fh.write("\n")
    print(f"{len(examples)} examples, {len(skel['vocab'])} vocab words -> {a.out}")


if __name__ == "__main__":
    main()
