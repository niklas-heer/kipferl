# behaviour: syntax.ClassDef.leaves-a-builtin-function-unbound
import functools
import logging
import math
import os
import sys
import time


class Tools:
    length = len
    show = print
    order = sorted
    biggest = max
    moment = time.gmtime
    folder = os.getcwd
    root = math.sqrt
    wrapped = staticmethod(len)
    partial = functools.partial(max, 5)
    upper = str.upper
    push = list.append
    own = lambda self, *rest: rest


class Special(Tools):
    pass


Tools.late = len
setattr(Tools, "later", sorted)

for cls in (Tools, Special):
    for tools in (cls, cls()):
        print(tools.length([1]), tools.order([2, 1], reverse=True), tools.biggest(1, 3))
        print(tools.moment(0).tm_year, tools.folder() == os.getcwd(), tools.root(9.0))
        print(tools.wrapped("ab"), tools.partial(7), tools.late("abc"), tools.later("ba"))
        print(tools.length is len, tools.order is sorted, tools.moment is time.gmtime)
        tools.show("shown")
    print(cls().own(1), cls.upper("x"))
    for name in ("upper", "push"):
        try:
            getattr(cls(), name)()
        except TypeError as error:
            print(name, type(error).__name__, error.args[0].endswith(f"to a '{cls.__name__}' object"))

made = type("Made", (), {"length": len, "order": sorted})
print(made().length("ab"), made().order("ba"))


class Utc(logging.Formatter):
    converter = time.gmtime


record = logging.LogRecord("app", logging.INFO, "app.py", 1, "started", (), None)
record.created = 0.0
layout = "%(asctime)s %(message)s"
print(Utc(layout, "%Y-%m-%d %H:%M:%S").format(record))
logging.Formatter.converter = time.gmtime
handler = logging.StreamHandler(sys.stdout)
handler.setFormatter(logging.Formatter(layout, "%H:%M"))
handler.emit(record)
