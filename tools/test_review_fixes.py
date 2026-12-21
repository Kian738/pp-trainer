"""Import fixes from the review of chapters 08/09: a listing broken over a page, the task start
after a figure or a new heading, and `stdin` from the book's run.
Run: uv run --no-project --python 3.14 --with pymupdf==2.2 python -I tools/test_review_fixes.py"""
import os
from collections import defaultdict
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import extract  # noqa: E402
from newexamples import reads_in_loop, stdin_of  # noqa: E402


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


LOOP = 'int main(void)\n{\n    char c;\n    do\n    {\n        printf("Nochmal? (j/n): ");\n        scanf(" %c", &c);\n    } while(c != \'n\');\n}\n'
ONCE = 'int main(void)\n{\n    int x;\n    printf("Zahl: ");\n    scanf("%d", &x);\n    for(int i = 0; i < 3; i++)\n    {\n        printf("%d", x);\n    }\n}\n'
RUN = "```sh\nu@h:~$ ./p\nNochmal? (j/n): j\nNochmal? (j/n): n\nu@h:~$ ./p\nNochmal? (j/n): x\n```"


class StdinFromTheRun(unittest.TestCase):
    def test_a_loop_that_reads_gets_the_first_runs_answers(self):
        self.assertTrue(reads_in_loop(LOOP))
        self.assertEqual(stdin_of(LOOP, RUN), "j n")

    def test_a_single_read_stays_his_input(self):
        self.assertFalse(reads_in_loop(ONCE))
        self.assertIsNone(stdin_of(ONCE, "```sh\nu@h:~$ ./p\nZahl: 5\n555\n```"))

    def test_no_run_no_stdin(self):
        self.assertIsNone(stdin_of(LOOP, "Kein Lauf."))


if __name__ == "__main__":
    unittest.main()
