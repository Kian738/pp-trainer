#!/usr/bin/env python3
"""pp-import: build pp's content folder from the script PDFs (Angabe + Lösung).

Run: pp-import --out DIR [--pdfs DIR ...]     (frozen, shipped next to pp)
     uv run --with pymupdf==2.2 python tools/pp_import.py --out DIR --pdfs DIR

Does what a maintainer does by hand (docs/content-format.md): extract.py on the Angabe PDFs,
extract.py on the Lösung PDFs, solutions.py, starting from tools/skeleton.json instead of an
existing content folder. The result replaces DIR only when every example was found.

Each --pdfs folder (default: Downloads, Desktop, Documents) and its direct subfolders are
searched; the first one that holds both kinds for every page of the skeleton wins. Exit 0: done; 2: no PDFs found; 1: anything else. The
last line on stdout is a one-line message for pp.
"""
import argparse
import contextlib
import faulthandler
import json
import os
import shutil
import sys

faulthandler.enable()
HERE = getattr(sys, "_MEIPASS", os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, HERE)
import extract  # noqa: E402
import solutions  # noqa: E402
import fitz  # noqa: E402

KINDS = ("Angabe", "Lösung")


def known_folders():
    """Downloads (also when moved to another drive), Desktop, Documents."""
    home = os.path.expanduser("~")
    roots = []
    if sys.platform == "win32":
        import ctypes
        from ctypes import wintypes
        import uuid

        downloads = uuid.UUID("{374DE290-123F-4565-9164-39C4925E467B}")
        guid = (ctypes.c_byte * 16).from_buffer_copy(downloads.bytes_le)
        path = ctypes.c_wchar_p()
        shell = ctypes.windll.shell32
        shell.SHGetKnownFolderPath.argtypes = [ctypes.c_void_p, wintypes.DWORD, wintypes.HANDLE, ctypes.POINTER(ctypes.c_wchar_p)]
        if shell.SHGetKnownFolderPath(ctypes.byref(guid), 0, None, ctypes.byref(path)) == 0:
            roots.append(path.value)
            ctypes.windll.ole32.CoTaskMemFree(path)
    roots += [os.path.join(home, n) for n in ("Downloads", "Desktop", "Documents")]
    return list(dict.fromkeys(os.path.normcase(os.path.abspath(r)) for r in roots))


def candidates(roots):
    for r in roots:
        if not os.path.isdir(r):
            continue
        yield r
        with contextlib.suppress(OSError):
            for e in sorted(os.scandir(r), key=lambda e: e.name):
                if e.is_dir():
                    yield e.path


def find_pdfs(roots, need):
    """The first folder whose Angabe and Lösung PDFs both cover the pages in `need`."""
    for d in candidates(roots):
        try:
            if all(need <= set(extract.load_pdfs(d, k)[0]) for k in KINDS):
                return d
        except (OSError, RuntimeError, ValueError):
            continue  # a damaged or password-protected PDF only rules out its own folder
    return None


def miss_message(lo, hi, roots):
    """The line for pp when nothing matched: names the folders that were really searched."""
    return f"Keine Skript-PDFs gefunden: Angabe und Lösung, S. {lo} bis {hi}, in {', '.join(roots)}."


def write_skeleton(skel, folder):
    os.makedirs(folder)
    for e in skel["examples"]:
        with open(os.path.join(folder, e["file"]), "w", encoding="utf-8", newline="\n") as fh:
            json.dump(e["data"], fh, ensure_ascii=False, indent=2)
            fh.write("\n")


def render_figures(skel, pdfs, folder):
    pages, _ = extract.load_pdfs(pdfs, "Angabe")
    for e in skel["examples"]:
        for fg in e["data"].get("figures") or []:
            doc, i = pages[fg["page"]]
            pix = doc[i].get_pixmap(dpi=200, clip=fitz.Rect(fg["box"]))
            with open(os.path.join(folder, fg["file"]), "wb") as fh:
                fh.write(pix.tobytes("png"))


def run(mod, args):
    """A tool's main() in this process (a frozen build has no Python to start); its chatter is dropped."""
    old = sys.argv
    sys.argv = [mod.__name__] + args
    try:
        with open(os.devnull, "w", encoding="utf-8") as null, contextlib.redirect_stdout(null), contextlib.redirect_stderr(null):
            mod.main()
    finally:
        sys.argv = old


def build(skel, pdfs, work):
    ang, loe = os.path.join(work, "ang"), os.path.join(work, "loe")
    write_skeleton(skel, ang)
    write_skeleton(skel, loe)
    render_figures(skel, pdfs, ang)
    vocab = os.path.join(work, "vocab.txt")
    with open(vocab, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(skel["vocab"]))
    run(extract, ["--pdfs", pdfs, "--content", ang, "--kind", "Angabe", "--vocab", vocab])
    run(extract, ["--pdfs", pdfs, "--content", loe, "--kind", "Lösung", "--vocab", vocab])
    run(solutions, ["--content", ang, "--loesung", loe])
    missing = []
    for e in skel["examples"]:
        with open(os.path.join(ang, e["file"]), encoding="utf-8") as fh:
            if not json.load(fh).get("line"):
                missing.append(e["data"]["id"])
    return ang, missing


def replace(src, dst):
    """Swap `src` in as `dst`; the old folder goes only after the new one is in place."""
    old = dst + ".old"
    shutil.rmtree(old, ignore_errors=True)
    if os.path.exists(dst):
        os.replace(dst, old)
    os.replace(src, dst)
    shutil.rmtree(old, ignore_errors=True)


def main():
    ap = argparse.ArgumentParser(prog="pp-import")
    ap.add_argument("--out", required=True, help="content folder to (re)build")
    ap.add_argument("--pdfs", action="append", default=[], help="folder to search, also its subfolders")
    ap.add_argument("--skeleton", default=os.path.join(HERE, "skeleton.json"))
    a = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8")
    with open(a.skeleton, encoding="utf-8") as fh:
        skel = json.load(fh)
    lo, hi = skel["pages"]
    roots = a.pdfs or known_folders()
    pdfs = find_pdfs(roots, set(range(lo, hi + 1)))
    if not pdfs:
        print(miss_message(lo, hi, roots))
        return 2
    out = os.path.abspath(a.out)
    work = out + ".import"
    shutil.rmtree(work, ignore_errors=True)
    try:
        ang, missing = build(skel, pdfs, work)
        if missing:
            print(f"{len(missing)} Aufgaben nicht im Skript gefunden, z. B. {missing[0]}; nichts geändert.")
            return 1
        replace(ang, out)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    print(f"Skript importiert: {len(skel['examples'])} Aufgaben aus {os.path.basename(pdfs)}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
