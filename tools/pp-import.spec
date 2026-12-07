# PyInstaller spec for pp-import. Build from the repo root:
#   uv run --no-project --python 3.14 --with-requirements tools/pp-import.requirements.txt pyinstaller tools/pp-import.spec
# PyMuPDF 2.2 finds tables with an ONNX layout model: its data and onnxruntime must be bundled,
# or find_tables silently falls back to another method and the script comes out different.
import os
import sys
from PyInstaller.utils.hooks import collect_all

here = os.path.abspath(SPECPATH)
datas, binaries, hidden = [(os.path.join(here, "skeleton.json"), ".")], [], []
for pkg in ("pymupdf", "onnxruntime"):
    d, b, h = collect_all(pkg)
    datas, binaries, hidden = datas + d, binaries + b, hidden + h

a = Analysis([os.path.join(here, "pp_import.py")], pathex=[here], binaries=binaries, datas=datas,
             hiddenimports=hidden, excludes=["tkinter"])

if sys.platform == "win32":
    # onnxruntime crashes (access violation on import) with an older MSVC runtime than it was built
    # with, and PyInstaller takes whichever copy it finds first on PATH. Use the system's current one.
    sysdir = os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "System32")
    crt = {"msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"}
    a.binaries = [(n, os.path.join(sysdir, os.path.basename(n)) if os.path.basename(n).lower() in crt else p, t)
                  for n, p, t in a.binaries]

pyz = PYZ(a.pure)
exe = EXE(pyz, a.scripts, a.binaries, a.datas, [], name="pp-import", console=True, upx=False)
