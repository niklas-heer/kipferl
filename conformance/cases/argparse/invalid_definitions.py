# behaviour: argparse.ArgumentParser.add_argument.rejects-bad-definitions
import argparse


def attempt(*names, **options):
    parser = argparse.ArgumentParser(prog="tool")
    try:
        parser.add_argument(*names, **options)
    except (ValueError, TypeError, argparse.ArgumentError) as error:
        print(names, type(error).__name__, error)
    else:
        print(names, "accepted")


attempt("name", dest="other")
attempt("--name", nargs=0)
attempt("name", required=True)
attempt("-n", "other")
attempt("--n", action="nothing")
attempt("--n", type="int")
attempt("--n", nargs=2, metavar=("A",))
attempt("--n", choices=["a"], default="b")
attempt("name", nargs="?", default="x")
attempt("name", nargs=0)
attempt("--")
