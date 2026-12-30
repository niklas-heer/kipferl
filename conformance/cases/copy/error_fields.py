# behaviour: copy.copy.keeps-the-fields-of-an-error
# behaviour: copy.deepcopy.keeps-the-fields-of-an-error
# behaviour: pickle.loads.keeps-the-fields-of-an-error
import copy
import pickle


class Missing(AttributeError):
    pass


class Refused(OSError):
    def __init__(self, number, text):
        super().__init__(number, text)
        self.place = [text]


def fields(error, names):
    return [type(error).__name__, error.args, str(error)] + [getattr(error, name) for name in names]


syntax = ["msg", "filename", "lineno", "offset", "text", "end_lineno", "end_offset"]
unicode = ["encoding", "object", "start", "end", "reason"]
system = ["errno", "strerror", "filename", "filename2"]
errors = [
    (AttributeError("gone", name="n", obj=[1]), ["name", "obj"]), (AttributeError("gone"), ["name", "obj"]),
    (Missing("gone", name="n", obj=[1]), ["name", "obj"]), (NameError("gone", name="n"), ["name"]),
    (UnboundLocalError("gone", name="n"), ["name"]), (ImportError("gone", name="n", path="p"), ["msg", "name", "path"]),
    (ImportError("gone"), ["msg", "name", "path"]), (ModuleNotFoundError("gone", name="n"), ["msg", "name", "path"]),
    (SyntaxError("odd", ("f.py", 1, 2, "text", 3, 4)), syntax), (SyntaxError("odd"), syntax),
    (IndentationError("odd", ("f.py", 1, 2, "text")), syntax),
    (UnicodeDecodeError("utf-8", b"\xff", 0, 1, "odd"), unicode), (UnicodeEncodeError("ascii", "é", 0, 1, "odd"), unicode),
    (UnicodeTranslateError("abc", 1, 2, "odd"), unicode[1:]), (OSError(2, "no"), system), (OSError(2, "no", "a"), system),
    (OSError(2, "no", "a", None, "b"), system), (OSError(13, "no", b"a"), system), (OSError("text"), system),
    (OSError(), system), (Refused(2, "no"), system + ["place"]), (StopIteration(5), ["value"]), (SystemExit(3), ["code"]),
    (KeyError("key"), [])
]
for error, names in errors:
    expected = fields(error, names)
    shown = fields(copy.copy(error), names)
    print(expected, shown)
    print([fields(copied, names) == shown for copied in [copy.deepcopy(error)] + [pickle.loads(pickle.dumps(error, protocol)) for protocol in range(3, 6)]])

error = AttributeError("gone", name="n")
error.extra = [1]
print(error.__reduce__(), OSError(2, "no", "a").__reduce__(), ImportError("gone", path="p").__reduce__())
print(copy.copy(error).extra is error.extra, copy.deepcopy(error).extra, copy.copy(error).name)
print(error.__setstate__({"name": "other", "more": 5}), error.name, error.more, error.__setstate__(None))
try:
    error.__setstate__([1])
except TypeError as problem:
    print(problem)
