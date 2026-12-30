# behaviour: argparse.ArgumentParser.add_argument.nargs-in-every-form
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse


def show(arguments, *specs):
    parser = argparse.ArgumentParser(prog="tool")
    for names, options in specs:
        parser.add_argument(*names, **options)
    try:
        print(arguments, parser.parse_args(arguments))
    except SystemExit as error:
        print(arguments, "exit", repr(error.code))


plus = (["names"], {"nargs": "+"})
star = (["names"], {"nargs": "*"})
question = (["name"], {"nargs": "?", "default": "none"})
two = (["pair"], {"nargs": 2, "type": int})
rest = (["rest"], {"nargs": argparse.REMAINDER})
flag = (["-f"], {"action": "store_true"})
option = (["--opt"], {"nargs": "?", "const": 7, "default": 1, "type": int})
several = (["--several"], {"nargs": "*", "default": [1]})

show([], plus)
show(["a"], plus)
show(["a", "b", "-f"], plus, flag)
show(["-f", "a", "b"], plus, flag)
show([], star)
show(["a", "b"], star)
show(["x"], question, star)
show(["x", "y", "z"], question, star)
show([], question)
show(["1", "2"], two)
show(["1"], two)
show(["1", "x"], two)
show(["1", "2", "3"], two)
show(["a", "-f", "--other", "b"], question, rest, flag)
show(["-f", "a", "-f", "b"], question, rest, flag)
show([], option)
show(["--opt"], option)
show(["--opt", "3"], option)
show(["--opt=3"], option)
show(["--opt", "x"], option)
show(["--several"], several)
show(["--several", "a", "b"], several)
show(["--several", "a", "--", "b"], several, question)
show(["--", "-f"], question, flag)
show(["-1", "2"], two)
show(["last", "a", "b"], (["first"], {}), (["middle"], {"nargs": "*"}), (["end"], {}))
