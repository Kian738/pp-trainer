"""newexamples: new script pages get their own example JSONs (pp. 187-238 had ended up in 06.01a).
Run: uv run --no-project --with pymupdf==2.2 python -I tools/test_newexamples.py"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from newexamples import expected_of, find_new, section_key, stub  # noqa: E402

RUN = "```sh\nab12cde@linux00:~/Code$ clang -o p p.c\nab12cde@linux00:~/Code$ ./p\na: 1\nb: 2  # Ausgabe\n```"


def box(key, page, lines=()):
    return {"k": "box", "ex": key, "printed": page, "box": {"lines": list(lines)}}


class NewExamples(unittest.TestCase):
    def test_a_misprinted_label_takes_the_section_number(self):
        self.assertEqual(section_key("7.4", "04.07o"), "07.04o")
        self.assertEqual(section_key("6.2", "06.02a"), "06.02a")
        self.assertEqual(section_key("6", "06.01a"), "06.01a")

    def test_only_unknown_labels_after_the_last_example_are_new(self):
        blocks = [{"k": "h2", "raw": ["4.6 Funktion printf"]}, box("04.06z", 105),
                  {"k": "h1", "raw": ["6 Funktionen"]}, box("06.01a", 186),
                  {"k": "h2", "raw": ["6.2 Funktionen deklarieren"]}, box("06.02a", 187, ["int f(void);"]),
                  {"k": "h2", "raw": ["7.4 Operatoren"]}, box("04.07o", 235)]
        new, fixed = find_new(blocks, set(), {"06.01a": {}}, 186)
        self.assertEqual([(n["key"], n["section"], n["page"]) for n in new],
                         [("06.02a", "6.2 Funktionen deklarieren", 187), ("07.04o", "7.4 Operatoren", 235)])
        self.assertEqual(new[0]["listing"], "int f(void);")
        self.assertEqual(fixed, [("04.07o", "07.04o", 235)])

    def test_a_stub_has_the_keys_of_an_example_in_order(self):
        ex = {"key": "07.04o", "page": 235, "section": "7.4 Operatoren"}
        d = stub(ex, "07.04o_signum")
        self.assertEqual(list(d), ["id", "label", "section", "page", "task", "expected", "explain", "figures"])
        self.assertEqual(d["label"], "07.04 o)")

    def test_expected_is_the_last_run_without_comments(self):
        self.assertEqual(expected_of(RUN), {"p.c": "a: 1\nb: 2"})
        self.assertEqual(expected_of("kein Lauf"), {})

    def test_an_address_in_the_output_is_no_expected_output(self):
        run = RUN.replace("a: 1", "&a in main: 0x16ba72c3c")
        self.assertEqual(expected_of(run), {})

    def test_without_a_run_the_compiler_output_is_expected(self):
        comp = "```sh\nab12cde@linux00:~/Code$ clang -o p p.c\np.c:3:1: warning: x\n```"
        self.assertEqual(expected_of(comp), {"p.c": "p.c:3:1: warning: x"})


if __name__ == "__main__":
    unittest.main()
