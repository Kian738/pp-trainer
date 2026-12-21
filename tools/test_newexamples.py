"""newexamples: new script pages get their own example JSONs (pp. 187-238 had ended up in 06.01a).
Run: uv run --no-project --with pymupdf==2.2 python -I tools/test_newexamples.py"""
import os
import json
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from newexamples import adopt_course_ids, drop_input_expected, expected_of, input_kind, find_new, section_key, stub  # noqa: E402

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

    def test_a_new_label_on_the_last_known_page_is_new(self):
        blocks = [{"k": "h2", "raw": ["8.1 if, else if und else"]}, box("08.01a", 238), box("08.01b", 238)]
        new, _ = find_new(blocks, set(), {"08.01a": {}}, 238)
        self.assertEqual([n["key"] for n in new], ["08.01b"])

    def test_a_key_only_example_takes_the_course_folder_name(self):
        with tempfile.TemporaryDirectory() as tmp:
            d = {"id": "08.01a", "label": "08.01 a)"}
            with open(os.path.join(tmp, "08.01a.json"), "w", encoding="utf-8") as fh:
                json.dump(d, fh)
            done = adopt_course_ids(tmp, {"08.01a": d, "07.04o": {"id": "07.04o_signum"}},
                                    {"08.01a": "08.01a_if_else", "07.04o": "07.04o_signum"})
            self.assertEqual(done, [("08.01a", "08.01a_if_else")])
            self.assertEqual(os.listdir(tmp), ["08.01a_if_else.json"])
            with open(os.path.join(tmp, "08.01a_if_else.json"), encoding="utf-8") as fh:
                self.assertEqual(json.load(fh)["id"], "08.01a_if_else")

    def test_input_and_arguments_are_found_in_the_listing(self):
        self.assertEqual(input_kind(None, "x", 'scanf("%d", &a);'), "reads input")
        self.assertEqual(input_kind(None, "x", "c = getchar();"), "reads input")
        self.assertEqual(input_kind(None, "x", "int main(int argc, char *argv[])"), "takes arguments")
        self.assertIsNone(input_kind(None, "x", 'printf("fgets");'))

    def test_a_solution_that_reads_input_has_no_expected_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            for cid, sol in (("08.04b", "c = getchar();"), ("08.05c", "putchar(c);")):
                with open(os.path.join(tmp, cid + ".json"), "w", encoding="utf-8") as fh:
                    json.dump({"id": cid, "expected": {"p.c": "x"}, "solution": sol}, fh)
            self.assertEqual(drop_input_expected(tmp), [("08.04b", "reads input")])
            with open(os.path.join(tmp, "08.05c.json"), encoding="utf-8") as fh:
                self.assertEqual(json.load(fh)["expected"], {"p.c": "x"})

    def test_a_stub_has_the_keys_of_an_example_in_order(self):
        ex = {"key": "07.04o", "page": 235, "section": "7.4 Operatoren"}
        d = stub(ex, "07.04o_signum")
        self.assertEqual(list(d), ["id", "label", "section", "page", "task", "expected", "explain", "figures"])
        self.assertEqual(d["label"], "07.04 o)")

    def test_expected_is_the_last_run_without_comments(self):
        self.assertEqual(expected_of(RUN), {"p.c": "a: 1\nb: 2"})
        self.assertEqual(expected_of("kein Lauf"), {})

    def test_a_last_prompt_without_dollar_is_no_output(self):
        run = RUN.replace("\n```", "\nab12cde@linux00:~/Code/08.03c_while_print_evens\n```")
        self.assertEqual(expected_of(run), {"p.c": "a: 1\nb: 2"})

    def test_an_address_in_the_output_is_no_expected_output(self):
        run = RUN.replace("a: 1", "&a in main: 0x16ba72c3c")
        self.assertEqual(expected_of(run), {})
        padded = RUN.replace("a: 1", "0x0000007b")
        self.assertEqual(expected_of(padded), {"p.c": "0x0000007b\nb: 2"})

    def test_without_a_run_the_compiler_output_is_expected(self):
        comp = "```sh\nab12cde@linux00:~/Code$ clang -o p p.c\np.c:3:1: warning: x\n```"
        self.assertEqual(expected_of(comp), {"p.c": "p.c:3:1: warning: x"})


if __name__ == "__main__":
    unittest.main()
