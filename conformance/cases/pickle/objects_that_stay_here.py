# behaviour: pickle.dumps.refuses-objects-of-this-process
import copy
import dataclasses
import enum
import json
import os
import pickle
import typing
import unittest


@dataclasses.dataclass
class Point:
    x: int = 1


def attempt(name, function):
    try:
        print(name, function())
    except (TypeError, AttributeError, pickle.PicklingError) as error:
        print(name, type(error).__name__, str(error).partition(" at 0x")[0])


values = {
    "environ": os.environ,
    "environb": os.environb,
    "field": dataclasses.fields(Point)[0],
    "forward reference": typing.ForwardRef("int"),
    "auto": enum.auto(),
    "decoder": json.JSONDecoder(),
}
for name, value in values.items():
    for protocol in range(6):
        attempt(f"{name} {protocol}", lambda: pickle.dumps(value, protocol))
    attempt(f"copy of {name}", lambda: copy.copy(value) and "copied")
    attempt(f"deep copy of {name}", lambda: copy.deepcopy(value) and "copied")
attempt("result", lambda: type(copy.copy(unittest.TestResult())).__name__)
attempt("result", lambda: pickle.dumps(unittest.TestResult()))
