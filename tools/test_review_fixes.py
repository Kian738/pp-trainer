"""Import fixes from the review of chapters 08/09: a listing broken over a page, the task start
after a figure or a new heading.
Run: uv run --no-project --python 3.14 --with pymupdf==2.2 python -I tools/test_review_fixes.py"""
import os
from collections import defaultdict
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract  # noqa: E402


def box(first, last, typ="c"):
    return {"type": typ, "rowinfo": [{"num": str(n)} for n in range(first, last + 1)]}


class ListingOverAPage(unittest.TestCase):
    def test_the_numbering_going_on_joins_the_boxes(self):
        self.assertTrue(extract.continues(box(1, 13), box(14, 20)))

    def test_a_new_listing_or_a_terminal_does_not(self):
        self.assertFalse(extract.continues(box(1, 13), box(1, 5)))
        self.assertFalse(extract.continues(box(1, 13), box(14, 20, "sh")))
        self.assertFalse(extract.continues(box(1, 13, "sh"), box(14, 20)))


class TaskStart(unittest.TestCase):
    """09.03d's run, then a heading with a code box, then 09.03e's text and listing; 09.03e's
    run and a figure, then 09.03f's sentence and listing."""

    def setUp(self):
        spec = [("box", "@ex d"), ("box", "$ ./p d"), ("h3", "### Mehrdimensionale Arrays"), ("p", "Arrays in Arrays."),
                ("box", "char a[4][4];"), ("p", "Doch wie genau?"), ("box", "@ex e"), ("box", "$ ./p e"),
                ("p", "Der hintere Index."), ("fig", "@fig f"), ("p", "Betrachten Sie:"), ("box", "@ex f")]
        self.lines, self.blocks = [], []
        for k, text in spec:
            b = {"k": k, "text": text, "s": len(self.lines), "e": len(self.lines) + 1}
            if k == "box":
                b["box"] = {"type": "sh" if text.startswith("$") else "c"}
            self.blocks.append(b)
            self.lines.append(text)
        sec = "09.03 Arrays"
        self.exs = [{"id": f"09.03{x}", "section": sec, "bi": i} for x, i in (("d", 0), ("e", 6), ("f", 11))]

    def test_a_heading_after_the_last_run_starts_the_task(self):
        res = extract.segment(self.blocks, self.lines, self.exs, defaultdict(list))
        self.assertTrue(res["09.03e"]["task"].startswith("### Mehrdimensionale Arrays"))
        self.assertNotIn("Mehrdimensionale", res["09.03d"]["explain"])

    def test_a_figure_ends_the_previous_explanation(self):
        res = extract.segment(self.blocks, self.lines, self.exs, defaultdict(list))
        self.assertEqual(res["09.03f"]["task"], "Betrachten Sie:")
        self.assertIn("@fig f", res["09.03e"]["explain"])

    def test_an_announced_figure_stays_in_the_task(self):
        self.blocks[8]["text"] = self.lines[8] = "Nachfolgende Abbildung zeigt den Code."
        res = extract.segment(self.blocks, self.lines, self.exs, defaultdict(list))
        self.assertTrue(res["09.03f"]["task"].startswith("Nachfolgende Abbildung"))


class OwnQuestionBeforeTheRun(unittest.TestCase):
    """08.02a, prose and its question a), then b), the book's run of 08.02b, then 08.02b's listing."""

    def setUp(self):
        spec = [("box", "@ex a"), ("p", "Für die Konstanten gilt."), ("p", "a) Führen Sie aus."), ("p", "b) Erweitern Sie."), ("box", "$ ./p"), ("box", "@ex b")]
        lines, blocks = [], []
        for k, text in spec:
            b = {"k": k, "text": text, "s": len(lines), "e": len(lines) + 1}
            if k == "box":
                b["box"] = {"type": "sh" if text.startswith("$") else "c"}
            blocks.append(b)
            lines.append(text)
        exs = [{"id": f"08.02{x}", "section": "08.02 switch", "bi": i} for x, i in (("a", 0), ("b", 5))]
        self.res = extract.segment(blocks, lines, exs, defaultdict(list))

    def test_the_own_question_starts_the_task(self):
        res = self.res
        self.assertEqual(res["08.02b"]["task"], "b) Erweitern Sie.\n$ ./p")
        self.assertNotIn("Erweitern", res["08.02a"]["explain"])

    def test_the_question_after_prose_belongs_to_the_task(self):
        res = self.res
        self.assertTrue(res["08.02a"]["task"].endswith("Für die Konstanten gilt.\na) Führen Sie aus."))
        self.assertEqual(res["08.02a"]["explain"], "")

    def test_a_question_right_before_the_next_listing_is_the_next_ones(self):
        lines = ["@ex c", "Mit Operatoren.", "c) Im Verzeichnis 04.05 d).", "@ex d"]
        blocks = [{"k": k, "text": t, "s": n, "e": n + 1} for n, (k, t) in enumerate(zip(("box", "p", "p", "box"), lines))]
        for b in (blocks[0], blocks[3]):
            b["box"] = {"type": "c"}
        exs = [{"id": f"04.05{x}", "section": "04.05 main", "bi": i} for x, i in (("c", 0), ("d", 3))]
        res = extract.segment(blocks, lines, exs, defaultdict(list))
        self.assertIn("c) Im Verzeichnis", res["04.05d"]["task"])
        self.assertNotIn("Im Verzeichnis", res["04.05c"]["task"])


if __name__ == "__main__":
    unittest.main()
