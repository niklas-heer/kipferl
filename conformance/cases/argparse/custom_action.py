# behaviour: argparse.Action.subclass-with-call
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse


class Collect(argparse.Action):
    def __init__(self, option_strings, dest, **kwargs):
        super().__init__(option_strings, dest, **kwargs)
        self.seen = 0

    def __call__(self, parser, namespace, values, option_string=None):
        self.seen += 1
        print("call", repr(values), repr(option_string), self.seen)
        if values == "bad":
            parser.error("bad value")
        if values == "worse":
            raise argparse.ArgumentError(self, "even worse")
        setattr(namespace, self.dest, str(values).upper())


parser = argparse.ArgumentParser(prog="tool")
action = parser.add_argument("--name", action=Collect, help="collects")
parser.add_argument("where", action=Collect)
print(action.dest, action.option_strings, action.nargs, action.required, action.help)
print(parser.parse_args(["--name", "a", "b", "--name=c"]))
for value in ("bad", "worse"):
    try:
        parser.parse_args(["x", "--name", value])
    except SystemExit as error:
        print("exit", repr(error.code))
