# behaviour: argparse.ArgumentParser.replaced-matcher-attributes
# behaviour: sys.modules.blocking-a-name-keeps-argparse-working
import argparse
import sys


class Parser(argparse.ArgumentParser):
    _negative_number_matcher = None


class Matcher:
    def match(self, text):
        return False


parser = Parser()
parser.add_argument("x")
print(parser.parse_args(["-3"]).x)

parser = argparse.ArgumentParser()
parser._negative_number_matcher = Matcher()
parser.add_argument("x", nargs="?")
print(parser.parse_known_args(["-z"])[1])

formatter = argparse.HelpFormatter("tool")
print("_whitespace_matcher" in formatter.__dict__, formatter._long_break_matcher.pattern)

sys.modules["re"] = None
print(parser.parse_args(["a"]).x)
