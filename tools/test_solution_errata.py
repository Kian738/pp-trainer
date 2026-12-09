import unittest

from solutions import fix_solution


class SolutionErrata(unittest.TestCase):
    def test_double_example_prints_the_size_of_a(self):
        wrong = 'printf("Bit: %zu\n", sizeof(float) * 8 );'
        self.assertIn("sizeof(a) * 8", fix_solution("05.04f_floating_64_bit", wrong))
        self.assertIn("sizeof(a) * 8", fix_solution("05.04e_floating_32_bit", wrong))
        self.assertEqual(fix_solution("05.04d_floating", wrong), wrong)


if __name__ == "__main__":
    unittest.main()
