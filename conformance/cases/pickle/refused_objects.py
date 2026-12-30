# behaviour: pickle.dumps.refuses-objects-without-a-state
import csv
import io
import os
import pickle
import re
import sys
import types


def outer():
    def inner():
        return "inner"

    class Local:
        pass

    return inner, Local


inner, Local = outer()
renamed = types.SimpleNamespace(call=lambda: 0)
letters = (letter for letter in "ab")
print(inner(), renamed.call(), next(letters))
with open(os.devnull) as file:
    values = {
        "generator": letters, "module": sys, "file": file, "match": re.match("a", "a"), "property": property(),
        "static": staticmethod(len), "keys": {}.keys(), "proxy": types.MappingProxyType({}),
        "reader": csv.reader([]), "writer": csv.writer(io.StringIO()),
    }
    for name, value in values.items():
        for place in (value, [value], {"key": value}):
            try:
                pickle.dumps(place)
            except TypeError as error:
                print(name, error)

for value in (inner, Local, Local(), [inner]):
    try:
        pickle.dumps(value)
    except AttributeError as error:
        print(type(error).__name__, error)
for value in (renamed.call, renamed):
    try:
        pickle.dumps(value)
    except pickle.PicklingError as error:
        print(str(error).split(" at 0x")[0], str(error).rsplit(">", 1)[1])
