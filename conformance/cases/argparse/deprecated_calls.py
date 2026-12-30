# behaviour: argparse.ArgumentParser.add_argument_group.deprecated-calls-warn-and-still-work
import argparse
import warnings

parser = argparse.ArgumentParser(prog="tool")
group = parser.add_argument_group("outer")
exclusive = parser.add_mutually_exclusive_group()


def show(call):
    with warnings.catch_warnings(record=True) as caught:
        warnings.simplefilter("always")
        result = call()
    print(type(result).__name__)
    for warning in caught:
        print(warning.category.__name__, warning.message)


show(lambda: group.add_argument_group("inner"))
show(lambda: exclusive.add_mutually_exclusive_group())
show(lambda: exclusive.add_argument_group("inner"))
show(lambda: group.add_mutually_exclusive_group())
for options in ({"type": int}, {"choices": [1]}, {"metavar": "M"}):
    name = "--" + list(options)[0]
    show(lambda: parser.add_argument(name, action=argparse.BooleanOptionalAction, **options))
print(parser.parse_args(["--type", "--no-choices"]))
