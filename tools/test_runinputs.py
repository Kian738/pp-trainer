"""args, stdin and expected from the book's run (runinputs.py).
Run: uv run --no-project --python 3.14 --with pymupdf==2.2 python -I tools/test_runinputs.py"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from runinputs import run_inputs  # noqa: E402

QUAD = ('int main(void)\n{\n    double a, b;\n    printf("a: ");\n    scanf("%lf", &a);\n'
        '    printf("b: ");\n    scanf("%lf", &b);\n    printf("Summe: %.1f\\n", a + b);\n}\n')
QUAD_RUN = ("```sh\nab12cde@linux00:~/Code/x$ clang -o p p.c\nab12cde@linux00:~/Code/x$ ./p\n"
            "a: 1\nb: 2\nSumme: 3.0\nab12cde@linux00:~/Code/x$\n```")
MENU = ('    printf("\\n+ Addieren\\n"\n           "Auswahl: ");\n    scanf(" %c", &c);\n')
ARGV = 'int main(int argc, char *argv[])\n{\n    for(int i = argc - 1; i > 0; i--) printf("%s\\n", argv[i]);\n}\n'
ARGV_RUN = "```c\n$ code p.c              # Programm schreiben\n$ ./p eins zwei drei\ndrei\nzwei\neins\n$\n```"


class RunInputs(unittest.TestCase):
    def test_typed_input_becomes_stdin_and_leaves_the_output(self):
        self.assertEqual(run_inputs(QUAD, QUAD_RUN), {"stdin": "1 2", "expected": {"p.c": "a: b: Summe: 3.0"}})

    def test_the_prompt_is_the_last_line_of_a_joined_format(self):
        run = "```sh\nu@h:~$ ./p\n\n+ Addieren\nAuswahl: +\n```"
        self.assertEqual(run_inputs(MENU, run)["stdin"], "+")

    def test_a_call_with_arguments_gives_args_and_its_output(self):
        self.assertEqual(run_inputs(ARGV, ARGV_RUN), {"args": ["eins", "zwei", "drei"], "expected": {"p.c": "drei\nzwei\neins"}})

    def test_addresses_give_args_but_no_expected(self):
        run = "```c\n$ ./p eins\nargv[0]: 0x16b93b668\n$\n```"
        self.assertEqual(run_inputs(ARGV, run), {"args": ["eins"]})

    def test_the_last_run_counts_and_p_c_is_no_run(self):
        run = QUAD_RUN.replace("./p\na: 1", "./p.c\na: 7\nb: 7\nSumme: 14.0\nab12cde@linux00:~/Code/x$ ./p\na: 1")
        self.assertEqual(run_inputs(QUAD, run)["stdin"], "1 2")

    def test_a_line_read_or_no_run_stays_his_input(self):
        fgets = QUAD.replace('scanf("%lf", &b)', "fgets(s, 20, stdin)")
        self.assertEqual(run_inputs(fgets, QUAD_RUN), {})
        self.assertEqual(run_inputs(QUAD, "Kein Lauf."), {})
        for fmt in ('"%c"', '"%5s"'):
            self.assertEqual(run_inputs(QUAD.replace('"%lf", &b', fmt + ", &b"), QUAD_RUN), {}, fmt)
        self.assertEqual(run_inputs(QUAD, QUAD_RUN.replace("a: 1", "a: Erster Mai")), {})


if __name__ == "__main__":
    unittest.main()
