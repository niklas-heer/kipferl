# behaviour: pickle.dumps.gives-the-bytes-of-cpython
# behaviour: pickle.loads.reads-its-own-data
import collections
import enum
import functools
import pickle


class Color(enum.Enum):
    RED = 1
    BLUE = "b"


class Level(enum.IntFlag):
    LOW = 1
    HIGH = 2


Point = collections.namedtuple("Point", "x y")


class Tagged(Point):
    pass


class Table(dict):
    pass


class Failed(Exception):
    def __init__(self, message, code):
        super().__init__(message, code)
        self.code = code


class Outer:
    class Inner:
        class Core:
            pass

    def method(self):
        return "called"


table = Table(a=1)
table.name = "t"
failed = Failed("no", 3)
failed.note = [1]
tagged = Tagged(1, 2)
tagged.w = 3
values = [
    None, True, False, 0, 255, 256, 65535, 65536, -1, 2**31 - 1, -2**31, 2**31, 2**62, -2**62, 1.5, -0.0, float("inf"),
    "", "a", "tab\tline\n\\ é€😀", "x" * 300, b"", b"\xff\x00", b"y" * 300, bytearray(b"ab"), bytearray(),
    (), (1,), (1, 2), (1, 2, 3), (1, 2, 3, 4), [], [1], [1, 2], {}, {"a": 1}, {"a": 1, "b": [2]},
    {1}, frozenset([1]), set(), ..., NotImplemented, range(1, 5, 2), slice(1, None), type(None), int, len, [].append,
    Color.RED, [Color.BLUE, Color.BLUE], Level.LOW, Point(1, 2), tagged, Point, table, failed, OSError(2, "no", "file"),
    KeyError("k"), collections.OrderedDict(a=1), collections.deque([1, 2], 5), collections.deque(),
    collections.defaultdict(list, {1: [2]}), collections.Counter("aab"), functools.partial(int, "3", base=8),
    Outer.Inner, Outer.Inner.Core, Outer.Inner(), Outer.method, print,
]
for value in values:
    print(type(value).__name__)
    for protocol in range(6):
        data = pickle.dumps(value, protocol)
        print(protocol, data, pickle.dumps(pickle.loads(data), protocol) == data)

for value in (Color.RED, Color.BLUE, Level.LOW | Level.HIGH, None, ..., NotImplemented, Point, len):
    print([pickle.loads(pickle.dumps(value, protocol)) is value for protocol in range(6)])
copied = pickle.loads(pickle.dumps(tagged))
print(Point.__module__, copied, copied.w, type(copied).__name__, pickle.loads(pickle.dumps(Outer().method))())
copied = pickle.loads(pickle.dumps(failed))
print(repr(copied), copied.args, copied.code, copied.note)
copied = pickle.loads(pickle.dumps(OSError(2, "no", "file")))
print(repr(copied), copied.filename, copied.errno, type(copied).__name__)
