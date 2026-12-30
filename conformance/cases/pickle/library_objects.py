# behaviour: pickle.loads.reads-objects-of-the-library
# behaviour: copy.copy.copies-objects-of-the-library
# behaviour: copy.deepcopy.copies-objects-of-the-library
import argparse
import array
import copy
import datetime
import io
import os
import pathlib
import pickle
import random
import re
import string
import time
import types
import typing
import uuid

pattern = re.compile("a(.)c", re.IGNORECASE)
moment = datetime.datetime(2020, 1, 2, 3, 4, 5, 6, tzinfo=datetime.timezone.utc)
east = datetime.timezone(datetime.timedelta(hours=1), "east")
values = {
    "path": pathlib.Path("a/b"), "pure": pathlib.PurePosixPath("/x"), "date": moment.date(), "moment": moment,
    "time": moment.time(), "delta": datetime.timedelta(1, 2), "east": east, "uuid": uuid.UUID(int=7),
    "array": array.array("i", [1, 2]), "space": types.SimpleNamespace(a=[1]), "record": time.gmtime(0),
    "size": os.terminal_size((80, 24)), "options": argparse.Namespace(verbose=True),
}
for name, value in values.items():
    results = [copy.copy(value), copy.deepcopy(value)]
    results.extend([pickle.loads(pickle.dumps(value, protocol)) for protocol in range(6)])
    print(name, [type(result) is type(value) and result == value for result in results], repr(results[-1]))

for value in (datetime.timezone.utc, typing.Any, string.Template):
    print([result is value for result in (copy.copy(value), copy.deepcopy(value), pickle.loads(pickle.dumps(value)))])
for found in (copy.deepcopy(pattern), pickle.loads(pickle.dumps(pattern))):
    print(found.pattern, found.flags, found.match("AbC").group(1))
union = pickle.loads(pickle.dumps(int | str))
print(union == (int | str))

for make in (copy.copy, copy.deepcopy, lambda value: pickle.loads(pickle.dumps(value))):
    data = io.BytesIO(b"one\ntwo\n")
    data.readline()
    text = io.StringIO("one\ntwo\n", newline="\r\n")
    text.readline()
    copied, other = make(data), make(text)
    data.write(b"XXX")
    print(copied.tell(), copied.read(), copied.getvalue(), other.tell(), repr(other.read()), repr(other.getvalue()))
    rolls = random.Random(5)
    rolls.random()
    again = make(rolls)
    expected = [rolls.randint(1, 100) for _ in range(5)]
    print([again.randint(1, 100) for _ in range(5)] == expected)
