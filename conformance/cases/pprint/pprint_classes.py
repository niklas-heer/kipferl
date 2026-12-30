# behaviour: pprint.pprint.classes-of-the-library
# profiles: full
import collections
import dataclasses
import types
from pprint import pprint

pprint(collections.OrderedDict((str(number) * 10, number) for number in range(8)))
groups = collections.defaultdict(list)
for number in range(8):
    groups[str(number) * 8] = [number] * 3
pprint(groups)
pprint(collections.Counter({"w" * 20 + str(number): number for number in range(5)}))
pprint(collections.deque(["word" * 5] * 6, maxlen=9))
pprint(collections.ChainMap({"a" * 40: 1}, {"b" * 40: 2}))
pprint(types.SimpleNamespace(alpha="x" * 30, beta="y" * 30, gamma=[1, 2, 3]))


@dataclasses.dataclass
class Point:
    x: int
    label: str
    path: list = dataclasses.field(default_factory=list)
    hidden: int = dataclasses.field(default=1, repr=False)


pprint(Point(1, "a"))
pprint(Point(1, "long text " * 5, ["item" * 4] * 5))
pprint([Point(1, "x" * 40), Point(2, "y" * 40)])


@dataclasses.dataclass
class Plain:
    text: str

    def __repr__(self):
        return f"<{self.text}>"


pprint([Plain("p" * 50), Plain("q" * 50)])
Row = collections.namedtuple("Row", "a b")
pprint([Row("x" * 40, "y" * 40)])
