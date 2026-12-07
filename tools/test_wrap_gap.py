"""wrap_gap: how a wrapped listing row joins its continuation (04.07b `"\ n"` bug).
Run: uv run --no-project --with pymupdf==2.2 python -I tools/test_wrap_gap.py"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from extract import errata, wrap_gap  # noqa: E402

FULL = 'printf("Diese Zeile ist von der nächsten durch ein Newline-Zeichen (\\"\\'


class WrapGap(unittest.TestCase):
    def test_a_full_row_was_cut_mid_token(self):
        self.assertEqual(wrap_gap(FULL.rjust(76), '    n\\") getrennt.\n");', 76), "")

    def test_extra_indent_is_a_real_space(self):
        self.assertEqual(wrap_gap("$ ./p1 && ./p2 && ./p3 && ./p4".rjust(76), "     && ./p5", 76), " ")

    def test_a_short_row_after_dot_or_hyphen_joins_tight(self):
        self.assertEqual(wrap_gap("code --install-extension ms-vscode.", "    hexeditor", 76), "")
        self.assertEqual(wrap_gap("[-Wincompatible-pointer-types-discards-", "    qualifiers]", 76), "")

    def test_a_short_row_broke_at_a_dropped_space(self):
        self.assertEqual(wrap_gap("warning: initializing 'int *'", "    with an ex-", 76), " ")

    def test_errata_fix_a_typo_of_the_script_only_in_its_example(self):
        wrong = 'Doppelbackslashs ("\\\\")vor.'
        self.assertEqual(errata("04.07c_escaping", wrong), 'Doppelbackslashs ("\\\\") vor.')
        self.assertEqual(errata("04.07b_escaping", wrong), wrong)


if __name__ == "__main__":
    unittest.main()
