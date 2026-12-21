#!/usr/bin/env python3
"""Extract the course script PDFs into the markup of docs/content-format.md.

Run: uv run --with pymupdf python tools/extract.py [--pdfs DIR] [--content DIR] [--debug-page N]

Contains no course text. Reads the 4 PDFs, writes content/script.md and rewrites
`task`, `explain`, `line`, `before` of every content/*.json (other keys untouched).
"""
import argparse
import glob
import json
import os
import re
import unicodedata
import shutil
import statistics
import sys
import warnings
from collections import Counter, defaultdict

warnings.filterwarnings("ignore")
import fitz  # noqa: E402

PDF_FIRST_PAGE = {"4034244": 69, "4042630": 112, "4049580": 134, "4055372": 157}
GRAY_BOX = 0.98
CW = 5.208  # monospace column width at 8.7 pt
H_SIZES = {17.9: "h1", 13.9: "h2", 12.0: "h3"}
SUP = str.maketrans("0123456789+-=()n", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿ")
PROMPT = re.compile(r"^[\w.\-]+@[\w.\-~]+:\S*\$(\s|$)")  # `~` tolerates the PDF typo `host~:/path`
LABEL = re.compile(r"^(\d{2}\.\d{2}|\d{3})\s*([a-z])\)?$")
TERMINAL = ".!?:;)”“\""
FIG_FONTS = ("HelveticaNeue", "LMSans")
WORDCH = "A-Za-zÀ-ɏ0-9_"
MARK_BOLD, MARK_ITALIC, MARK_CODE = 1, 2, 4  # inline style bits of a character


def log(*a):
    print(*a, file=sys.stderr)


# ----------------------------------------------------------------------------- loading
def first_page(name):
    """The printed number of a script PDF's first page: from its Moodle id, else from "S. 69 - 111"."""
    m = re.search(r"mdl_ct_(\d+)_", name)
    if m and m.group(1) in PDF_FIRST_PAGE:
        return PDF_FIRST_PAGE[m.group(1)]
    m = re.search(r"S\.\s*(\d+)\s*-\s*\d+", name)
    return int(m.group(1)) if m else None


def load_pdfs(pdfdir, kind="Angabe"):
    """printed page -> (doc, index); later PDF wins. Only the PDFs whose name has `kind`
    ("Angabe" or "Lösung"): the lecture versions of the script differ in layout."""
    pages = {}
    order = []
    # Case-insensitive on every OS: glob is case-sensitive off Windows, the setup counts ".PDF".
    for f in sorted(os.path.join(pdfdir, n) for n in os.listdir(pdfdir) if n.lower().endswith(".pdf")):
        name = unicodedata.normalize("NFC", os.path.basename(f))
        first = first_page(name)
        if first is None or kind not in name:
            continue
        order.append((first, f))
    order.sort()
    problems = []
    for first, f in order:
        doc = fitz.open(f)
        for i, pg in enumerate(doc):
            printed = first + i
            seen = header_page_number(pg)
            if seen != printed:
                problems.append((os.path.basename(f), i, printed, seen))
            pages[printed] = (doc, i)
    return pages, problems


def header_page_number(pg):
    # only text that is visible: a listing can be in the PDF twice, one copy clipped away
    for b in pg.get_text("dict", flags=fitz.TEXTFLAGS_DICT | fitz.TEXT_CLIP)["blocks"]:
        if b["type"] != 0:
            continue
        for l in b["lines"]:
            if l["bbox"][3] < 90:
                for s in l["spans"]:
                    t = s["text"].strip()
                    if t.isdigit():
                        return int(t)
    return None


# ----------------------------------------------------------------------------- spans
class Span:
    __slots__ = ("x0", "y0", "x1", "y1", "base", "font", "size", "flags", "color", "text")

    def __init__(self, s):
        self.x0, self.y0, self.x1, self.y1 = s["bbox"]
        self.base = s["origin"][1]
        self.font = s["font"]
        self.size = round(s["size"], 1)
        self.flags = s["flags"]
        self.color = s["color"]
        self.text = s["text"].replace("", "≤").replace("⇡", "π")

    @property
    def cy(self):
        return (self.y0 + self.y1) / 2

    @property
    def cx(self):
        return (self.x0 + self.x1) / 2

    @property
    def sup(self):
        return (bool(self.flags & 1) and self.size <= 8.5) or self.sub

    @property
    def sub(self):
        return self.font.startswith("LMSans8") and self.text.strip().isalpha()

    @property
    def bold(self):
        return "Bold" in self.font

    @property
    def italic(self):
        """TUMNeueHelvetica-Italic; the figure and maths fonts (HelveticaNeue, LM*, CM*) are no emphasis."""
        return ("Italic" in self.font or "Oblique" in self.font) and not self.font.startswith(FIG_FONTS + ("CM",))

    @property
    def mono(self):
        return "Menlo" in self.font or "Mono" in self.font or "Courier" in self.font

    @property
    def style(self):
        """MARK_* bits of the span. Code wins: the PDF's Menlo-Bold is code, not bold text."""
        if self.sup or self.figfont:
            return 0
        if self.mono:
            return MARK_CODE
        return (MARK_BOLD if self.bold else 0) | (MARK_ITALIC if self.italic else 0)

    @property
    def figfont(self):
        f = self.font
        if f.startswith(FIG_FONTS):
            return True
        return f.startswith("Menlo") and self.size not in (8.7, 9.5)


def page_spans(pg):
    out = []
    # only text that is visible: a listing can be in the PDF twice, one copy clipped away
    for b in pg.get_text("dict", flags=fitz.TEXTFLAGS_DICT | fitz.TEXT_CLIP)["blocks"]:
        if b["type"] != 0:
            continue
        for l in b["lines"]:
            for s in l["spans"]:
                if s["text"] != "":
                    out.append(Span(s))
    return out


def is_box_fill(d):
    f = d.get("fill")
    return bool(f) and all(abs(c - GRAY_BOX) < 0.011 for c in f) and d["rect"].width > 100 and d["rect"].height < 40


# ----------------------------------------------------------------------------- boxes
def build_boxes(pg):
    rows = sorted((d["rect"] for d in pg.get_drawings() if is_box_fill(d)), key=lambda r: r.y0)
    boxes = []
    for r in rows:
        # stripes of two listings can interleave (a hidden copy): continue the box whose last row ends here
        open_box = next((b for b in boxes if abs(r.y0 - b["rows"][-1].y1) < 1.5 and abs(r.x0 - b["rows"][-1].x0) < 1), None)
        if open_box:
            open_box["rows"].append(r)
        else:
            boxes.append({"rows": [r]})
    for b in boxes:
        b["y0"] = b["rows"][0].y0
        b["y1"] = b["rows"][-1].y1
        b["x0"] = b["rows"][0].x0
        b["x1"] = max(r.x1 for r in b["rows"])
    # a hidden copy (clipped away, see page_spans) lies over the visible box: keep one of them
    kept = []
    for b in boxes:
        if not any(min(b["y1"], k["y1"]) - max(b["y0"], k["y0"]) > 0.5 * (b["y1"] - b["y0"]) and abs(b["x0"] - k["x0"]) < 2 for k in kept):
            kept.append(b)
    return kept


def fill_box(box, spans):
    x0 = box["x0"]
    nrows = len(box["rows"])
    cells = [[] for _ in range(nrows)]
    nums = [None] * nrows
    taken = []
    for s in spans:
        if not (box["y0"] - 1 <= s.cy <= box["y1"] + 1) or s.x0 < x0 - 16:
            continue
        taken.append(s)
        k = min(range(nrows), key=lambda i: abs((box["rows"][i].y0 + box["rows"][i].y1) / 2 - s.cy))
        if s.size == 6.0 and s.x1 <= x0 + 1 and s.text.strip().isdigit():
            nums[k] = s.text.strip()
        elif s.x0 >= x0 - 2:
            cells[k].append(s)
    rowinfo = []
    for k in range(nrows):
        line = ""
        comment_at = None
        for s in sorted(cells[k], key=lambda s: s.x0):
            col = round((s.x0 - x0) / CW)
            if col < len(line):
                col = len(line)
            line += " " * (col - len(line))
            if comment_at is None and s.color == 0xB2B2B2 and s.text.lstrip().startswith("#"):
                comment_at = len(line) + (len(s.text) - len(s.text.lstrip()))
            line += s.text
        rowinfo.append({"num": nums[k], "text": line.replace("⏎", " "), "comment_at": comment_at})
    box["rowinfo"] = rowinfo
    return taken


# typos of the script itself, proven by its Lösung: (id, wrong, right). Applied to the task text.
ERRATA = [
    ("04.07c_escaping", '("\\\\")vor.', '("\\\\") vor.'),  # Lösung: "\\") vor.\\n"
]


def errata(ex_id, text):
    for i, wrong, right in ERRATA:
        if i == ex_id:
            text = text.replace(wrong, right)
    return text


WRAP_INDENT = 4  # a wrapped listing row continues 4 columns in


def wrap_gap(row, cont, cols):
    """what joins a wrapped row to its continuation. A space that stood at the break
    shows as indent beyond WRAP_INDENT; a row filled to the last column was cut
    mid-token (`"\` | `n"`); a short row broke after - . / or at a dropped space."""
    row = row.rstrip()
    if len(cont) - len(cont.lstrip(" ")) > WRAP_INDENT:
        return " "
    if len(row) >= cols or row.endswith(("-", ".", "/")):
        return ""
    return " "


def box_lines(box):
    """logical lines of a box, continuation rows merged; classify sh / c."""
    sh = any(PROMPT.match(r["text"].strip()) for r in box["rowinfo"] if r["text"].strip())
    # a box without line numbers has no continuation rows: every printed row is a line
    numbered = any(r["num"] is not None for r in box["rowinfo"])
    lines = []
    cols = round((box["x1"] - box["x0"]) / CW)
    last = ""
    for r in box["rowinfo"]:
        txt = r["text"]
        if not txt.strip():
            if r["num"] is not None:
                lines.append("")
            continue
        if numbered and r["num"] is None and lines:
            cont = txt.strip()
            prev = lines[-1]
            if sh and cont.startswith("#") and " #" not in prev.split("$", 1)[-1]:
                lines[-1] = prev.rstrip() + "  " + cont
            else:
                lines[-1] = prev.rstrip() + wrap_gap(last, txt, cols) + cont
            last = txt
            continue
        if sh and r["comment_at"] is not None:
            ca = r["comment_at"]
            txt = txt[:ca].rstrip() + "  " + txt[ca:]
        lines.append(txt.rstrip())
        last = txt
    while lines and lines[-1] == "":
        lines.pop()
    box["lines"] = lines
    box["type"] = "sh" if sh else "c"
    box["empty"] = not any(l.strip() for l in lines)
    return box


# ----------------------------------------------------------------------------- tables / figures
def find_tables(pg, boxes, spans, figrects=()):
    out = []
    try:
        tabs = pg.find_tables()
    except Exception:
        return out
    for t in tabs.tables:
        bb = fitz.Rect(t.bbox)
        rows = t.extract()
        if len(rows) == 2 and len(rows[0]) >= 2:
            cols = [(c or "").split(chr(10)) for c in rows[1]]
            if len(cols[0]) > 1 and len({len(c) for c in cols}) == 1:
                rows = [rows[0]] + [[c[i] for c in cols] for i in range(len(cols[0]))]
        if len(rows) < 2 or len(rows[0]) < 2:
            continue
        if any(not (bb & fr).is_empty and (bb & fr).get_area() > 0.3 * bb.get_area() for fr in figrects):
            continue
        bad = False
        for b in boxes:
            br = fitz.Rect(b["x0"], b["y0"], b["x1"], b["y1"])
            inter = bb & br
            if not inter.is_empty and inter.get_area() > 0.2 * min(bb.get_area(), br.get_area()):
                bad = True
        if bad:
            continue
        inside = [s for s in spans if bb.x0 - 1 <= s.cx <= bb.x1 + 1 and bb.y0 - 1 <= s.cy <= bb.y1 + 1]
        if not inside:
            continue
        figchars = sum(len(s.text) for s in inside if s.font.startswith(("CM", "LM")))
        if figchars / (sum(len(s.text) for s in inside) or 1) > 0.2:
            continue
        nonempty = sum(1 for r in rows for c in r if c and c.strip())
        if nonempty / sum(len(r) for r in rows) < 0.5:
            continue
        out.append({"bbox": bb, "rows": rows})
    return out


def figure_clusters(pg):
    dr = [d for d in pg.get_drawings() if not is_box_fill(d)]
    dr = [d for d in dr if not (abs(d["rect"].width - 17) < 1 and abs(d["rect"].height - 17) < 1)]
    dr = [d for d in dr if d["rect"].height > 0.3 or d["rect"].width > 0.3]
    if not dr:
        return []
    return [c for c in pg.cluster_drawings(drawings=dr) if c.width > 40 and c.height > 25]


# ----------------------------------------------------------------------------- text lines
def sup_text(t):
    t = t.strip()
    if t.isalpha():
        return t
    if all(c in "0123456789+-=()n" for c in t):
        return t.translate(SUP)
    return "^" + t


def make_line(sp):
    return make_styled_line(sp)[0]


def make_styled_line(sp):
    """-> (text, styles): the line's text, and one list of MARK_* bits per character."""
    out = ""
    st = []
    prev = None
    for s in sorted(sp, key=lambda s: s.x0):
        t = sup_text(s.text) if s.sup else s.text
        if prev is not None and not s.sup:
            gap = s.x0 - prev.x1
            if gap > 1.2 and not out.endswith(" ") and not t.startswith(" "):
                out += " "
                st.append(0)
        out += t
        st += [s.style] * len(t)
        prev = s
    # re.sub(r"[ \t]+", " ", out).strip(), carried along the styles
    text, styles = [], []
    for ch, b in zip(out, st):
        if ch in " \t" and text and text[-1] == " ":
            continue
        text.append(" " if ch in " \t" else ch)
        styles.append(b)
    return strip_styled("".join(text), styles)


def strip_styled(text, styles, lead=None):
    """`text.lstrip(lead).strip()`, carried along the styles (lead None: whitespace only)."""
    a = len(text) - len(text.lstrip(lead))
    text, styles = text[a:], styles[a:]
    a = len(text) - len(text.lstrip())
    b = len(text.rstrip())
    return text[a:b], styles[a:b]


def group_lines(spans):
    main = sorted((s for s in spans if not s.sup), key=lambda s: (s.base, s.x0))
    groups = []
    for s in main:
        if groups and abs(groups[-1]["base"] - s.base) <= 2.2:
            groups[-1]["sp"].append(s)
        else:
            groups.append({"base": s.base, "sp": [s]})
    for s in (s for s in spans if s.sup):
        near = [g for g in groups if abs(g["base"] - s.base) <= 9]
        adj = [g for g in near if any(not m.sup and -3 <= s.x0 - m.x1 <= 2 for m in g["sp"])]
        best = min(adj or near or groups, key=lambda g: abs(g["base"] - s.base), default=None)
        if best and abs(best["base"] - s.base) <= 9:
            best["sp"].append(s)
        else:
            groups.append({"base": s.base, "sp": [s]})
    for g in groups:
        g["base"] = statistics.median([s.base for s in g["sp"] if not s.sup] or [g["base"]])
        g["x0"] = min(s.x0 for s in g["sp"])
        g["x1"] = max((s.x1 for s in g["sp"] if not s.sup), default=g["x0"])
        g["text"], g["styles"] = make_styled_line(g["sp"])
        vis = [s for s in g["sp"] if not s.sup and s.text.strip()]
        g["size"] = max((s.size for s in vis), default=10.9)
        g["first"] = min(g["sp"], key=lambda s: s.x0)
        g["bold"] = bool(vis) and all(s.bold for s in vis)
        # inline code (Menlo) is set smaller than the text: a line of it is no footnote
        g["mono"] = bool(vis) and all("Menlo" in s.font or "Mono" in s.font or "Courier" in s.font for s in vis)
        g["y0"] = min(s.y0 for s in g["sp"])
    groups.sort(key=lambda g: g["base"])
    return [g for g in groups if g["text"]]


# ----------------------------------------------------------------------------- page parse
def parse_page(printed, doc, idx, figdefs, report):
    pg = doc[idx]
    margin = 99.0 if printed % 2 else 71.0
    spans = [s for s in page_spans(pg) if s.cy >= 90]
    clusters = figure_clusters(pg)
    # grey stripes inside a diagram (its background, a hex dump, a disassembly) or past the text
    # column (clipped parts of an embedded slide) are part of the figure, not a code box
    all_boxes = build_boxes(pg)
    boxes = [b for b in all_boxes
             if b["x1"] <= 530 and not any(not (fitz.Rect(b["x0"], b["y0"], b["x1"], b["y1"]) & c).is_empty for c in clusters)]
    taken = set()
    for b in boxes:
        for s in fill_box(b, spans):
            taken.add(id(s))
        box_lines(b)
    free = [s for s in spans if id(s) not in taken]
    tabs = find_tables(pg, all_boxes, free, [fitz.Rect(*fd["box"]) for fd in figdefs])
    tab_rects = [t["bbox"] for t in tabs]
    regions = []
    for c in clusters:
        if any(not (c & t).is_empty and (c & t).get_area() > 0.5 * c.get_area() for t in tab_rects):
            continue
        regions.append({"rect": c, "file": None, "cap": ""})
    for fd in figdefs:
        r = fitz.Rect(*fd["box"])
        hit = None
        for g in regions:
            inter = g["rect"] & r
            if g["file"] is None and not inter.is_empty and inter.get_area() > 0.3 * min(g["rect"].get_area(), r.get_area()):
                hit = g
                break
        if hit:
            hit["rect"] = hit["rect"] | r
            hit["file"], hit["cap"] = fd["file"], fd.get("caption", "")
        else:
            regions.append({"rect": r, "file": fd["file"], "cap": fd.get("caption", "")})
    labels, rest = [], []
    for s in free:
        if s.x0 < margin - 10:
            t = s.text.strip()
            m = LABEL.match(t)
            if m:
                labels.append({"text": t, "key": m.group(1) + m.group(2), "y": s.cy})
            elif t not in ("M", "C", ""):
                report["margin_other"].append((printed, t))
            continue
        rest.append(s)
    left = []
    for s in rest:
        if any(t.x0 - 1 <= s.cx <= t.x1 + 1 and t.y0 - 1 <= s.cy <= t.y1 + 1 for t in tab_rects):
            continue
        if any(g["rect"].x0 - 2 <= s.cx <= g["rect"].x1 + 2 and g["rect"].y0 - 2 <= s.cy <= g["rect"].y1 + 2 for g in regions):
            continue
        left.append(s)
    stray = [s for s in left if s.figfont and not s.sub]
    if stray:
        report["stray_fig"][printed] = (len(stray), stray[0].text[:20])
        left = [s for s in left if not s.figfont or s.sub]
    nfig = 0
    for g in regions:
        if g["file"] is None:
            report["dropped_figs"].append(printed)
            nfig += 1
            g["file"] = f"fig-p{printed}-{nfig}.png"
            g["cap"] = f"Abbildung S. {printed}"
            report["render"].append((doc, idx, g["rect"], g["file"]))
    lines = group_lines(left)
    stream = [{"y": b["y0"], "k": "box", "box": b} for b in boxes]
    stream += [{"y": t["bbox"].y0, "k": "table", "t": t} for t in tabs]
    stream += [{"y": g["rect"].y0, "k": "fig", "g": g} for g in regions]
    stream += [{"y": ln["y0"], "k": "line", "ln": ln} for ln in lines]
    stream.sort(key=lambda e: (e["y"], e["k"] != "fig"))
    blocks = []
    cur = None
    prev_base = None

    def flush():
        nonlocal cur
        if cur:
            blocks.append(cur)
        cur = None

    for e in stream:
        k = e["k"]
        if k != "line":
            flush()
            prev_base = None
            if k == "box":
                blocks.append({"k": "box", "box": e["box"], "y": e["y"]})
            elif k == "table":
                blocks.append({"k": "table", "rows": e["t"]["rows"], "y": e["y"]})
            elif e["g"]["file"]:
                blocks.append({"k": "fig", "file": e["g"]["file"], "cap": e["g"]["cap"], "y": e["y"]})
            continue
        ln = e["ln"]
        txt = ln["text"]
        fs = ln["first"]
        hk = None
        if ln["bold"] and fs.bold:
            for sz, kk in H_SIZES.items():
                if abs(ln["size"] - sz) < 0.35:
                    hk = kk
            # a bold line in body size at the margin that is not a sentence is a run-in subheading
            if (hk is None and abs(ln["size"] - 10.9) < 0.35 and abs(ln["x0"] - margin) < 2 and len(txt) < 70
                    and not re.search(r"[.:,;!?]$", txt) and not txt.startswith("•") and not re.match(r"^[a-z]\)", txt)):
                hk = "h3"
        gap = ln["base"] - prev_base if prev_base is not None else 999
        if hk:
            if cur and cur["k"] == hk and gap < 22:
                cur["lines"].append(txt)
            else:
                flush()
                cur = {"k": hk, "lines": [txt], "y": ln["y0"]}
        else:
            # inline code wrapped onto its own line continues the open paragraph; a code line on its
            # own (a syntax line) stays apart like before
            cont_code = ln["mono"] and cur is not None and cur["k"] == "p" and not cur.get("end") and gap <= 21
            small = ln["size"] < 10.2 and not cont_code
            sty = ln["styles"]
            is_bullet = txt.startswith("•")
            letter = re.match(r"^[a-z]\)(\s|$)", txt) is not None
            newpara = (cur is None or cur["k"] in ("h1", "h2", "h3") or gap > 21 or is_bullet or letter
                       or small != cur.get("small", False) or (cur.get("k") == "p" and cur.get("end")))
            if newpara:
                flush()
                cur = {"k": "bullet" if is_bullet else ("fn" if small else "p"), "lines": [], "styles": [], "y": ln["y0"],
                       "small": small, "indent": ln["x0"] - margin}
                if is_bullet:
                    txt, sty = strip_styled(txt, sty, "•")
            cur["lines"].append(txt)
            cur["styles"].append(sty)
            if cur["k"] == "p" and re.search(r"[.:!?][”’)\"]?$", txt) and ln["x1"] < margin + 425 - 2 * 10.9:
                cur["end"] = True
        prev_base = ln["base"]
    flush()
    return {"printed": printed, "blocks": blocks, "labels": labels}


# ----------------------------------------------------------------------------- text assembly
def build_vocab(pages, extra_texts):
    voc = set()
    for p in pages:
        for b in p["blocks"]:
            if b["k"] in ("p", "bullet", "fn", "h1", "h2", "h3"):
                for ln in b["lines"]:
                    for w in re.findall(rf"[{WORDCH}]+(?:-[{WORDCH}]+)*", ln[:-1] if ln.endswith("-") else ln):
                        voc.add(w)
    for t in extra_texts:
        for w in re.findall(rf"[{WORDCH}]+(?:-[{WORDCH}]+)*", t):
            voc.add(w)
    return voc


def join_lines(lines, voc):
    return join_styled(lines, [[0] * len(l) for l in lines], voc)[0]


def join_styled(lines, styles, voc):
    """Joins wrapped lines (undoing hyphenation) -> (text, styles). The text never depends on styles."""
    out, ost = "", []
    for ln, st in zip(lines, styles):
        ln, st = strip_styled(ln, st)
        if not out:
            out, ost = ln, st
            continue
        left = re.search(rf"([{WORDCH}\-]*[{WORDCH}])-$", out)
        right = re.match(rf"([{WORDCH}]+(?:-[{WORDCH}]+)*)", ln)
        if left and right:
            l, r = left.group(1), right.group(1)
            if r in ("und", "oder", "bzw", "sowie"):
                out, ost = out + " " + ln, ost + [0] + st
            elif l + r in voc:
                out, ost = out[:-1] + ln, ost[:-1] + st
            elif l + "-" + r in voc:
                out, ost = out + ln, ost + st
            elif r[0].isupper() or r[0].isdigit():
                out, ost = out + ln, ost + st
            else:
                out, ost = out[:-1] + ln, ost[:-1] + st
        else:
            out, ost = out + " " + ln, ost + [0] + st
    text, styles = [], []
    for ch, b in zip(out, ost):
        if ch.isspace():
            if text and text[-1] != " ":
                text.append(" ")
                styles.append(b)
            continue
        text.append(ch)
        styles.append(b)
    return strip_styled("".join(text), styles)


def esc_plain(t):
    return t.replace("*", "\\*").replace("`", "\\`")


def marked(text, styles):
    """The text with inline marks: **bold**, *italic*, ***both***, `code` (docs/content-format.md).
    Literal `*` and backticks are escaped. A star mark keeps its edges free of spaces and never
    touches a letter or digit outside (the reader would not take it as a mark), so such a style
    is dropped; two star marks never touch."""
    n = len(text)
    st = list(styles)
    for i, ch in enumerate(text):  # a space between two characters of one style belongs to it
        if ch == " " and 0 < i < n - 1 and st[i - 1] == st[i + 1]:
            st[i] = st[i - 1]
    out, closed, i = [], False, 0
    while i < n:
        j = i
        while j < n and st[j] == st[i]:
            j += 1
        seg, s = text[i:j], st[i]
        lead, trail = len(seg) - len(seg.lstrip()), len(seg.rstrip())
        core = seg[lead:trail]
        before = text[i + lead - 1] if i + lead > 0 else ""
        after = text[i + trail] if i + trail < n else ""
        code = bool(s & MARK_CODE)
        ok = bool(s) and bool(core) and (code or not (before.isalnum() or after.isalnum() or (closed and lead == 0)))
        if ok:
            m = "`" if code else "*" * (2 * bool(s & MARK_BOLD) + bool(s & MARK_ITALIC))
            body = core.replace("`", "\\`") if code else esc_plain(core)
            out.append(seg[:lead] + m + body + m + seg[trail:])
            closed = not code and trail == len(seg)
        else:
            out.append(esc_plain(seg))
            closed = False
        i = j
    return "".join(out)


def continues(prev, box):
    """A listing broken over a page: the page's first box goes on with the line numbers of the
    previous page's last box (08.01b: lines 1-13 on p. 238, 14-... on p. 239)."""
    if prev.get("type") != "c" or box.get("type") != "c":
        return False
    last = [r["num"] for r in prev.get("rowinfo", []) if r["num"] is not None]
    first = [r["num"] for r in box.get("rowinfo", []) if r["num"] is not None]
    return bool(last and first) and int(first[0]) == int(last[-1]) + 1


def assemble(pages, voc, report):
    out = []
    pending = []
    for p in pages:
        out.append({"k": "page", "n": p["printed"]})
        for bi, b in enumerate(p["blocks"]):
            k = b["k"]
            if k in ("p", "bullet", "fn"):
                nb = {"k": k, "raw": b["lines"], "styles": b["styles"]}
                if bi == 0 and k in ("p", "bullet"):
                    prevb = out[-2] if len(out) >= 2 else None
                    if prevb and prevb["k"] in ("p", "bullet"):
                        pt = join_lines(prevb["raw"], voc)
                        cont = False
                        if k == "p" and b["indent"] >= 15 and prevb["k"] == "bullet":
                            cont = True
                        # a quiz option (its box reads "? ") starts its own line, like a lettered task
                        elif k == "p" and not re.match(r"^([a-z]\)|\?)(\s|$)", b["lines"][0]) \
                                and (pt[-1:] not in TERMINAL or pt.endswith("-")):
                            cont = True
                        if cont:
                            prevb["raw"] = prevb["raw"] + b["lines"]
                            prevb["styles"] = prevb["styles"] + b["styles"]
                            report["crosspage"].append(p["printed"])
                            continue
                out.append(nb)
            elif k in ("h1", "h2", "h3"):
                out.append({"k": k, "raw": b["lines"]})
            elif k == "table":
                out.append({"k": "table", "rows": b["rows"], "printed": p["printed"]})
            elif k == "fig":
                out.append({"k": "fig", "file": b["file"], "cap": b["cap"]})
            elif k == "box":
                # the last block before this page (a listing over three pages leaves only markers)
                prevb = next((x for x in reversed(out) if x["k"] != "page"), None) if bi == 0 else None
                if prevb and prevb["k"] == "box" and continues(prevb["box"], b["box"]):
                    prevb["box"]["lines"] = prevb["box"]["lines"] + b["box"]["lines"]
                    prevb["box"]["rowinfo"] = prevb["box"]["rowinfo"] + b["box"]["rowinfo"]
                    prevb["box"]["empty"] = prevb["box"]["empty"] and b["box"]["empty"]
                    report["crosspage"].append(p["printed"])
                    continue
                out.append({"k": "box", "box": b["box"], "y": b["y"], "printed": p["printed"], "ex": None})
        boxes = [x for x in out if x["k"] == "box" and x["printed"] == p["printed"]]
        for lab in p["labels"]:
            cands = []
            for x in boxes:
                bx = x["box"]
                d = 0 if bx["y0"] - 4 <= lab["y"] <= bx["y1"] + 4 else min(abs(lab["y"] - bx["y0"]), abs(lab["y"] - bx["y1"]))
                cands.append((d, x))
            cands.sort(key=lambda c: c[0])
            if cands and cands[0][0] <= 30:
                x = cands[0][1]
                if x["ex"]:
                    report["label_dup"].append((lab["key"], x["ex"]))
                else:
                    x["ex"] = lab["key"]
            else:
                report["label_nobox"].append((p["printed"], lab["key"]))
                pending.append((len(out), p["printed"], lab["key"]))
    for idx, pn, key in reversed(pending):
        # behind the quiz options, but not behind the page marker that follows the last one
        j, last = idx, idx
        while j < len(out) and (out[j]["k"] == "page" or (out[j]["k"] == "p" and out[j]["raw"][0].startswith("?"))):
            j += 1
            if out[j - 1]["k"] != "page":
                last = j
        idx = last
        empty = {"empty": True, "type": "c", "lines": [], "y0": 0, "y1": 0, "x0": 0, "x1": 0}
        out.insert(idx, {"k": "box", "box": empty, "y": 0, "printed": pn, "ex": key, "synthetic": True})
    return out


def table_md(rows, voc):
    cleaned = []
    for r in rows:
        cells = [join_lines((c or "").split("\n"), voc).replace("|", "\\|") for c in r]
        # a row without a first cell, or after a first cell that breaks off ("\a , \b ,", "… bzw."),
        # is the second line of the row above
        cont = len(cleaned) > 1 and re.search(r"(,| bzw\.| und| oder)$", cleaned[-1][0]) is not None
        if len(cleaned) > 1 and (not cells[0] or cont) and any(cells):
            prev = cleaned[-1]
            for i, c in enumerate(cells):
                if c:
                    prev[i] = (prev[i] + " " + c).strip()
            continue
        cleaned.append(cells)
    n = max(len(r) for r in cleaned)
    cleaned = [r + [""] * (n - len(r)) for r in cleaned]
    lines = ["| " + " | ".join(cleaned[0]) + " |", "|" + "|".join(["---"] * n) + "|"]
    lines += ["| " + " | ".join(r) + " |" for r in cleaned[1:]]
    return lines


def render(blocks, voc, id_for_key):
    """-> script lines; fills b['s'], b['e'] (line range) on every block."""
    lines = []
    for b in blocks:
        k = b["k"]
        body = []
        if k == "page":
            body = [f"@page {b['n']}"]
        elif k in ("h1", "h2", "h3"):
            b["text"] = join_lines(b["raw"], voc)
            body = [{"h1": "# ", "h2": "## ", "h3": "### "}[k] + b["text"]]
        elif k in ("p", "fn"):
            b["text"], sty = join_styled(b["raw"], b["styles"], voc)
            body = [marked(b["text"], sty)]
        elif k == "bullet":
            b["text"], sty = join_styled(b["raw"], b["styles"], voc)
            body = ["• " + marked(b["text"], sty)]
        elif k == "table":
            body = table_md(b["rows"], voc)
        elif k == "fig":
            body = [("@fig " + b["file"] + (" " + b["cap"] if b["cap"] else ""))]
        elif k == "box":
            bx = b["box"]
            if b["ex"]:
                body.append("@ex " + id_for_key[b["ex"]])
            elif bx["empty"]:
                b["s"] = b["e"] = len(lines)
                b["dropped"] = True
                continue
            if not (bx["empty"] and b.get("synthetic")):  # a quiz anchor has no listing: no empty fence
                body.append("```" + bx["type"])
                body += [] if bx["empty"] else bx["lines"]
                body.append("```")
        if lines:
            lines.append("")
        b["s"] = len(lines)
        lines += body
        b["e"] = len(lines)
    return lines


# ----------------------------------------------------------------------------- segmentation
def sec_num(s):
    m = re.match(r"^(\d+(?:\.\d+)*)\s", s)
    return m.group(1) if m else None


def norm_title(s):
    s = re.sub(r"^\d+(?:\.\d+)*\s+", "", s)
    s = s.replace("–", "-").replace("—", "-")
    return re.sub(r"\s+", " ", s).strip().casefold()


def is_cand(b):
    return b["k"] in ("h1", "h2", "h3") or (b["k"] == "p" and re.match(r"^[a-z]\) ", b["text"]) is not None)


def segment(blocks, lines, exs, report):
    """exs: list of dicts (in script order) with id, section, bi (block index of own listing)."""
    n = len(blocks)
    res = {}

    def adj(j, lo):
        while j - 1 >= lo and blocks[j - 1]["k"] == "page":
            j -= 1
        return j

    def slice_text(a, b):
        txt = "\n".join(lines[a:b]).strip("\n")
        if all(l.strip() == "" or l.startswith("@page ") for l in txt.split("\n")):
            return ""
        return txt

    def is_q(b):
        return b["k"] == "p" and re.match(r"^[a-z]\) ", b["text"]) is not None

    # A question with the listing's own letter right below it ("b) Wieviele ...?" under 05.07b) belongs to
    # that listing's task, not to the next example; it runs up to the next candidate, box or listing.
    post = {}
    for i, ex in enumerate(exs):
        nxt = exs[i + 1]["bi"] if i + 1 < len(exs) else n
        a = ex["bi"] + 1
        while a < nxt and blocks[a]["k"] == "page":
            a += 1
        # prose about the listing may come first (08.02a: "Für die Auswahlkonstanten ...", then
        # "a) Führen Sie das obige Program ... aus"); the task takes it along with the question
        q = a
        while q < nxt and (blocks[q]["k"] == "page" or (blocks[q]["k"] in ("p", "bullet") and not is_cand(blocks[q]))):
            q += 1
        # across prose only when the next example has its own question or heading after it; else
        # the question is the next example's, misnumbered (04.05d's "c) Im Verzeichnis 04.05 d)")
        if q > a and not any(is_cand(blocks[j]) for j in range(q + 1, nxt)):
            q = a
        if q < nxt and is_q(blocks[q]) and blocks[q]["text"][0] == ex["id"][5:6]:
            b = q + 1
            while b < nxt and (blocks[b]["k"] == "page" or (blocks[b]["k"] in ("p", "bullet") and not is_cand(blocks[b]))):
                b += 1
            while b - 1 > q and blocks[b - 1]["k"] == "page":
                b -= 1
            post[i] = (a, b)

    for i, ex in enumerate(exs):
        L = ex["bi"]
        prevL = exs[i - 1]["bi"] if i else -1
        lo = post[i - 1][1] if (i - 1) in post else prevL + 1
        R = list(range(lo, L))
        boxes_in = [j for j in R if blocks[j]["k"] == "box" and not blocks[j].get("dropped")]
        same = i > 0 and sec_num(ex["section"]) == sec_num(exs[i - 1]["section"])
        if not boxes_in:
            T = lo if (same or i == 0) else None
        else:
            after = [j for j in R if j > boxes_in[-1] and is_cand(blocks[j])]
            # No heading after the last box, but one after the previous example's last run: the
            # boxes below it illustrate the new topic ("### Mehrdimensionale Arrays", `char a[4][4];`
            # before 09.03e), so the task starts at the heading.
            runs = [j for j in boxes_in if (blocks[j].get("box") or {}).get("type") == "sh"]
            heads = [j for j in R if (not runs or j > runs[-1]) and blocks[j]["k"] in ("h2", "h3")]
            # The example's own question before its boxes ("b) Erweitern Sie ...", then the book's
            # run, then the listing: 08.02b) starts the task.
            own = [j for j in R if j < boxes_in[-1] and is_q(blocks[j]) and blocks[j]["text"][0] == ex["id"][5:6]]
            T = after[0] if after else (own[-1] if own else (heads[0] if same and heads else L))
        # With no question or heading after the last box, the paragraphs between that box and the
        # listing ("Betrachten Sie den nachfolgenden Code.") are the task; the previous example's
        # explanation keeps them too.
        lead = None
        if boxes_in and same and T == L:
            # after the last box or figure: a figure ends the previous explanation (09.03e), unless
            # the paragraph before it announces it ("Nachfolgende Abbildung zeigt ...", 05.09f)
            def ends(j):
                pv = next((x for x in range(j - 1, lo - 1, -1) if blocks[x]["k"] != "page"), None)
                return pv is None or not (blocks[pv]["k"] == "p" and re.search(r"\b(nach)?folgend", blocks[pv]["text"], re.I))
            last = max([boxes_in[-1]] + [j for j in R if j > boxes_in[-1] and blocks[j]["k"] == "fig" and ends(j)])
            lead = next((j for j in R if j > last and blocks[j]["k"] != "page"), None)
            # A sentence broken by a code box ("Bindet man <complex.h> ein, [box] stehen ...") starts
            # before that box.
            while (lead is not None and lead - 2 >= lo and blocks[lead]["k"] == "p" and blocks[lead]["text"][:1].islower()
                   and blocks[lead - 1]["k"] == "box" and blocks[lead - 2]["k"] == "p"
                   and not blocks[lead - 2]["text"].rstrip().endswith(".")):
                lead -= 2
        hd = None
        if not same:
            title = norm_title(ex["section"])
            for j in R:
                b = blocks[j]
                if b["k"] in ("h2", "h3") and norm_title(b["text"]) == title:
                    hd = j
                    break
            if hd is None:
                for j in R:
                    b = blocks[j]
                    if b["k"] in ("h2", "h3") and (title in norm_title(b["text"]) or norm_title(b["text"]) in title):
                        hd = j
                        break
            if hd is None:
                num = sec_num(ex["section"])
                for j in R:
                    b = blocks[j]
                    if num and b["k"] in ("h1", "h2") and sec_num(b["text"]) == num:
                        hd = j
                        report.setdefault("sec_by_number", []).append(ex["id"])
                        break
            if hd is None:
                report["sec_heading_missing"].append(ex["id"])
        if not same and hd is not None:
            T = hd if T is None or not boxes_in else min(T, hd)
        if T is None:
            T = lo
        if not same and i > 0:
            hs = [j for j in R if blocks[j]["k"] in ("h1", "h2")]
            Eend = min([T] + hs[:1])
        elif i == 0:
            Eend = 0
        else:
            Eend = T
        T = adj(T, lo)
        Eend = adj(Eend, lo) if i > 0 else 0
        if Eend > T:
            Eend = T
        ex["T"], ex["E"] = T, Eend
        TT = adj(lead, lo) if lead is not None else T
        task = slice_text(blocks[TT]["s"], blocks[L]["s"])
        if i in post:
            a, b = post[i]
            q = slice_text(blocks[a]["s"], blocks[b]["s"] if b < n else len(lines))
            task = (task + "\n\n" + q).strip("\n") if task else q
        res[ex["id"]] = {"task": task, "line": blocks[TT]["s"]}
        # explain of previous
        if i > 0:
            p = exs[i - 1]
            start = blocks[post[i - 1][1]]["s"] if (i - 1) in post else blocks[p["bi"]]["e"]
            res[p["id"]]["explain"] = slice_text(start, blocks[Eend]["s"])
        # before
        bt = slice_text(blocks[Eend]["s"], blocks[T]["s"]) if (not same or i == 0) else ""
        res[ex["id"]]["beforetext"] = bt
        if bt:
            nums = [sec_num(blocks[j]["text"]) for j in range(Eend, T) if blocks[j]["k"] == "h2"]
            nums = [x for x in nums if x]
            cur = sec_num(ex["section"])
            res[ex["id"]]["before"] = {"from": nums[0] if nums else cur, "to": nums[-1] if nums else cur,
                                       "line": blocks[Eend]["s"]}
        elif i > 0 and same:
            pass
    last = exs[-1]
    start = blocks[post[len(exs) - 1][1]]["s"] if (len(exs) - 1) in post and post[len(exs) - 1][1] < n else blocks[last["bi"]]["e"]
    res[last["id"]]["explain"] = slice_text(start, len(lines))
    return res


# ----------------------------------------------------------------------------- validation helpers
def sh_runs(text, exe):
    """-> (outputs of commands that run/compile exe, all non-prompt output lines of the sh boxes)"""
    outs, allout = [], []
    cur = None
    in_sh = False
    pat = re.compile(r"(\./" + re.escape(exe) + r"(\s|$))|(\b" + re.escape(exe) + r"\.c\b)")
    for l in text.split("\n"):
        if l.startswith("```sh"):
            in_sh = True
            continue
        if l.startswith("```"):
            in_sh = False
            if cur is not None:
                outs.append(cur)
            cur = None
            continue
        if not in_sh:
            continue
        m = PROMPT.match(l)
        if m:
            if cur is not None:
                outs.append(cur)
            cur = [] if pat.search(l[m.end():]) else None
        else:
            l = re.sub(r"\s{2}#.*$", "", l).rstrip()
            allout.append(l)
            if cur is not None:
                cur.append(l)
    if cur is not None:
        outs.append(cur)
    return ["\n".join(o).rstrip() for o in outs], "\n".join(allout).rstrip()


def clean_expected(s):
    return "\n".join(l.rstrip() for l in s.rstrip().split("\n")).rstrip() if s else ""


def norm_ws(s):
    return re.sub(r"\s+", "", s.replace("­", "")).replace("“", '"').replace("”", '"')


# ----------------------------------------------------------------------------- main
def main():
    ap = argparse.ArgumentParser()
    here = os.path.dirname(os.path.abspath(__file__))
    ap.add_argument("--pdfs", required=True)
    ap.add_argument("--content", default=os.path.join(here, "..", "content"))
    ap.add_argument("--backup")
    ap.add_argument("--debug-page", type=int)
    ap.add_argument("--show-missing", action="store_true")
    ap.add_argument("--no-write", action="store_true")
    ap.add_argument("--kind", default="Angabe", help='"Angabe" or "Lösung": which PDFs of --pdfs to read')
    ap.add_argument("--vocab", help="file of extra words for hyphen joining, one per line (pp_import.py)")
    a = ap.parse_args()
    content = os.path.abspath(a.content)
    report = {"margin_other": [], "stray_fig": {}, "dropped_figs": [], "render": [], "crosspage": [], "label_dup": [],
              "label_nobox": [], "label_fixed": [], "sec_heading_missing": []}

    # examples
    exfiles = sorted(f for f in glob.glob(os.path.join(content, "*.json")))
    examples = {}
    for f in exfiles:
        with open(f, encoding="utf-8") as fh:
            d = json.load(fh)
        examples[d["id"]] = {"file": f, "data": d}
    id_for_key = {}
    for i, e in examples.items():
        m = re.match(r"^(\d{2}\.\d{2})\s*([a-z])\)$", e["data"]["label"])
        id_for_key[m.group(1) + m.group(2)] = i
    figs_by_page = defaultdict(list)
    for e in examples.values():
        for fg in e["data"].get("figures") or []:
            figs_by_page[fg["page"]].append(fg)

    if a.backup and not os.path.exists(a.backup):
        shutil.copytree(content, a.backup)

    pdfpages, problems = load_pdfs(a.pdfs, a.kind)
    log("page-number mismatches:", problems)
    nums = sorted(pdfpages)
    pages = []
    for pn in nums:
        doc, idx = pdfpages[pn]
        pages.append(parse_page(pn, doc, idx, figs_by_page.get(pn, []), report))
    old_texts = []
    for e in examples.values():
        old_texts += [e["data"].get("task", ""), e["data"].get("explain", "")]
    if a.vocab:
        with open(a.vocab, encoding="utf-8") as fh:
            old_texts += fh.read().split("\n")
    voc = build_vocab(pages, old_texts)
    blocks = assemble(pages, voc, report)
    # resolve label typos in the script: a key on several boxes keeps the box on the JSON page;
    # leftovers (unknown/duplicate keys) fill ids that have no box, matched by JSON page
    bykey = defaultdict(list)
    for b in blocks:
        if b["k"] == "box" and b["ex"]:
            bykey[b["ex"]].append(b)
    leftover = []
    for key, bl in bykey.items():
        if key not in id_for_key:
            leftover += bl
            continue
        want = examples[id_for_key[key]]["data"]["page"]
        keep = min(bl, key=lambda b: abs(b["printed"] - want))
        leftover += [b for b in bl if b is not keep]
    placed = {b["ex"] for b in blocks if b["k"] == "box" and b["ex"] and b not in leftover}
    for b in leftover:
        b["ex"] = None
    for key, i in sorted(id_for_key.items()):
        if key in placed:
            continue
        want = examples[i]["data"]["page"]
        cand = [b for b in leftover if b["ex"] is None and abs(b["printed"] - want) <= 1]
        if cand:
            b = min(cand, key=lambda b: abs(b["printed"] - want))
            b["ex"] = key
            report["label_fixed"].append((i, b["printed"]))
    lines = render(blocks, voc, id_for_key)

    if a.debug_page:
        for b in blocks:
            pass
        print("\n".join(lines))
        return

    exs = []
    for bi, b in enumerate(blocks):
        if b["k"] == "box" and b["ex"]:
            exs.append({"id": id_for_key[b["ex"]], "bi": bi, "section": examples[id_for_key[b["ex"]]]["data"]["section"]})
    found = Counter(e["id"] for e in exs)
    missing = [i for i in examples if i not in found]
    dups = [i for i, c in found.items() if c > 1]
    seg = segment(blocks, lines, exs, report) if exs else {}

    script = "\n".join(lines) + "\n"
    summary = []
    # page markers
    pm = [int(m.group(1)) for m in re.finditer(r"^@page (\d+)$", script, re.M)]
    pm_ok = sorted(pm) == list(range(nums[0], nums[-1] + 1))
    summary.append(f"@page markers: {len(pm)} (expected {nums[-1] - nums[0] + 1}, each once: {pm_ok})")

    # write
    if not a.no_write:
        with open(os.path.join(content, "script.md"), "w", encoding="utf-8", newline="\n") as fh:
            fh.write(script)
        for old in glob.glob(os.path.join(content, "fig-p*.png")):
            os.remove(old)
        for doc, idx, rect, name in report["render"]:
            pgx = doc[idx]
            clip = (fitz.Rect(rect) + (-6, -6, 6, 6)) & pgx.rect
            pgx.get_pixmap(matrix=fitz.Matrix(2, 2), clip=clip).save(os.path.join(content, name))
        for i, e in examples.items():
            d = e["data"]
            r = seg.get(i)
            if not r:
                continue
            d["task"] = errata(i, r["task"])
            d["explain"] = r.get("explain", "")
            d["line"] = r["line"]
            if "before" in r:
                d["before"] = r["before"]
            else:
                d.pop("before", None)
            with open(e["file"], "w", encoding="utf-8", newline="\n") as fh:
                json.dump(d, fh, ensure_ascii=False, indent=2)
                fh.write("\n")

    # ---- validation
    mism, mism_len = [], []
    for i, e in examples.items():
        d = e["data"]
        r = seg.get(i)
        if not r or not isinstance(d.get("expected"), dict):
            continue
        for fn, want in d["expected"].items():
            exe = re.sub(r"\.c$", "", fn)
            outs, allout = sh_runs(r.get("explain", ""), exe)
            w = clean_expected(want)
            if any(clean_expected(s) == w for s in outs):
                continue
            if w and any(w in clean_expected(s) for s in outs) or (w and w in clean_expected(allout)):
                mism_len.append((i, fn))
                continue
            if not w and not any(outs):
                continue
            mism.append((i, fn, w[:70], [s[:70] for s in outs][:2], allout[:70]))
    leaks = []
    for i, e in examples.items():
        r = seg.get(i)
        if not r:
            continue
        for fn in (e["data"].get("expected") or {}):
            exe = re.sub(r"\.c$", "", fn)
            s, _ = sh_runs(r["task"], exe)
            if any(x.strip() for x in s):
                leaks.append((i, fn))
    cov = []
    for i, e in examples.items():
        r = seg.get(i)
        if not r:
            continue
        d = e["data"]
        newtxt = r["task"] + "\n" + r.get("explain", "")
        if "before" in r:
            bl = r["before"]["line"]
            newtxt = "\n".join(lines[bl:bl + 100000]) if False else newtxt
        newn = norm_ws(newtxt)
        scriptn = norm_ws(script)
        total = miss = miss_all = 0
        for old in (d.get("task", ""), d.get("explain", "")):
            for sent in re.split(r"\n+|(?<=[.!?])\s+", old):
                sn = norm_ws(sent)
                if len(sn) < 12:
                    continue
                total += len(sn)
                if sn not in newn:
                    miss += len(sn)
                    if sn not in scriptn:
                        miss_all += len(sn)
                        if a.show_missing:
                            print('MISSING', i, '|', sent[:160])
        cov.append((i, total, miss, miss_all))

    print("=== SUMMARY")
    print(f"examples in json: {len(examples)}; anchors found: {len(exs)}; missing: {missing}; duplicated: {dups}")
    print("\n".join(summary))
    print(f"script.md: {len(script.encode('utf-8'))} bytes, {len(lines)} lines")
    print(f"expected mismatches (strict, lenient also fails): {len(mism)}")
    for m in mism:
        print("  ", m)
    print(f"expected matched only leniently: {len(mism_len)}", mism_len)
    print("task contains own run:", leaks)
    print("label problems:", report["label_dup"], report["label_nobox"], "typo-fixed:", report["label_fixed"])
    print("section heading not found for:", report["sec_heading_missing"])
    print("dropped (unreferenced) figure regions on pages:", sorted(set(report["dropped_figs"])))
    print("stray figure-font text on pages:", report["stray_fig"])
    print("margin texts not label/M/C:", report["margin_other"][:20])
    print("cross-page joins on pages:", sorted(set(report["crosspage"])))
    bad = [(i, t, m, ma) for i, t, m, ma in cov if t and m / t > 0.02]
    print(f"coverage outliers (>2% of old chars missing from same example): {len(bad)} of {len(cov)}")
    for i, t, m, ma in bad:
        print(f"   {i}: {m}/{t} = {100 * m / t:.1f}%  (not anywhere in script: {ma})")
    tables = [(b["printed"], len(b["rows"]), len(b["rows"][0])) for b in blocks if b["k"] == "table"]
    print("tables emitted (page, rows, cols):", tables)
    print("box counts:", Counter(b["box"]["type"] for b in blocks if b["k"] == "box" and not b.get("dropped")),
          "empty-dropped:", sum(1 for b in blocks if b.get("dropped")))


if __name__ == "__main__":
    main()
