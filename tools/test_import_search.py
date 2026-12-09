"""PDF search of pp-import: upper-case .PDF names, a damaged PDF, the message.
Run: uv run --no-project --with pymupdf==2.2 python -I tools/test_import_search.py"""
import os
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract  # noqa: E402
import pp_import  # noqa: E402


class ImportSearch(unittest.TestCase):
    def test_upper_case_pdf_names_are_loaded(self):
        with tempfile.TemporaryDirectory() as d:
            for n in ("Angabe 01.PDF", "Angabe 02.pdf", "notes.txt"):
                open(os.path.join(d, n), "w").close()
            seen = []
            with mock.patch.object(extract, "first_page", side_effect=lambda n: seen.append(n)), \
                    mock.patch.object(extract.fitz, "open") as op:
                extract.load_pdfs(d, "Angabe")
            self.assertEqual(sorted(seen), ["Angabe 01.PDF", "Angabe 02.pdf"])
            op.assert_not_called()

    def test_a_damaged_pdf_skips_only_its_folder(self):
        with tempfile.TemporaryDirectory() as d:
            bad, good = os.path.join(d, "a_bad"), os.path.join(d, "b_good")
            os.mkdir(bad)
            os.mkdir(good)

            def fake(folder, kind):
                if folder in (d, bad):
                    raise RuntimeError("cannot open broken document")
                return ({1: None, 2: None}, [])

            with mock.patch.object(extract, "load_pdfs", side_effect=fake):
                self.assertEqual(pp_import.find_pdfs([d], {1, 2}), good)

    def test_the_miss_message_names_the_searched_folders(self):
        msg = pp_import.miss_message(5, 9, ["D:/Skript", "E:/x"])
        self.assertIn("D:/Skript, E:/x", msg)
        self.assertNotIn("Downloads", msg)


if __name__ == "__main__":
    unittest.main()
