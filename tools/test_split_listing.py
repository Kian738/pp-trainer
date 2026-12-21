"""A program the script prints as several listings (09.05a) gets one whole solution.
Run: uv run --no-project python -I tools/test_split_listing.py"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from solutions import whole_program  # noqa: E402

READ = "int read_vector(double *v)\n{\n    return 0;\n}\n"
EXPLAIN = ("Die Funktion skaliert:\n\n```c\nvoid scale_vector(double v[], int n, int s)\n{\n}\n```\n\n"
           "```sh\nab12cde@linux00:~$ ./p\n```\n\n```c\n    char a[4];\n```\n\n"
           "```c\nint main()\n{\n    read_vector(0);\n}\n```\n\n```c\nvoid later(void)\n{\n}\n```")


class SplitListing(unittest.TestCase):
    def test_the_functions_of_the_explanation_up_to_main_join_the_listing(self):
        whole = whole_program(READ, EXPLAIN)
        self.assertTrue(whole.startswith("#include <stdio.h>\n\nint read_vector"))
        self.assertIn("void scale_vector(double v[], int n, int s)\n{\n}\n\nint main()", whole)
        self.assertNotIn("char a[4]", whole)
        self.assertNotIn("later", whole)

    def test_a_whole_program_or_a_snippet_stays_as_it_is(self):
        prog = "#include <stdio.h>\n\nint main(void)\n{\n}\n"
        self.assertEqual(whole_program(prog, EXPLAIN), prog)
        snippet = "    x = 1;\n"
        self.assertEqual(whole_program(snippet, EXPLAIN), snippet)

    def test_without_main_in_the_explanation_nothing_is_added(self):
        self.assertEqual(whole_program(READ, "```c\nvoid f(void)\n{\n}\n```"), READ)


if __name__ == "__main__":
    unittest.main()
