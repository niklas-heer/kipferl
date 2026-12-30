# behaviour: argparse.Namespace.repr-equality-and-membership
# known-failure: vars() lists attributes in an order that changes from run to run, so Namespace prints them unsorted
# known-signature: gives another result from run to run
import argparse

space = argparse.Namespace(a=1, b="two")
print(space, repr(space) == str(space))
print(space == argparse.Namespace(a=1, b="two"), space == argparse.Namespace(a=1), space != 3)
print("a" in space, "c" in space)
space.c = [3]
print(sorted(space.__dict__.items()))
print(argparse.Namespace(**{"a-b": 1, "ok": 2}))
try:
    space.missing
except AttributeError as error:
    print(type(error).__name__, error)
