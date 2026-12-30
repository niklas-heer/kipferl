# behaviour: operator.itemgetter.getters-print-copy-and-check-their-arguments
import copy
import operator
import pickle


class Tree:
    def __init__(self, **fields):
        self.__dict__.update(fields)


def show(call):
    try:
        print(repr(call()))
    except Exception as error:
        print(type(error).__name__, error)


item, attr, method = operator.itemgetter, operator.attrgetter, operator.methodcaller
rows = [(3, "c"), (1, "a"), (2, "b")]
tree = Tree(left=Tree(size=2), size=5)
many = list(range(30))
for call in (
    lambda: sorted(rows, key=item(1)),
    lambda: item(0, -1, slice(1, 3))([1, 2, 3, 4]),
    lambda: item(*many)(many) == tuple(many),
    lambda: item("k")({"k": 1}),
    lambda: item(5)([1]),
    lambda: attr("left.size", "size")(tree),
    lambda: attr("left.size")(tree),
    lambda: attr("left..size")(tree),
    lambda: attr("wrong")(tree),
    lambda: method("split", ",", maxsplit=1)("a,b,c"),
    lambda: method("name", 1)("a"),
    lambda: item(),
    lambda: attr(),
    lambda: attr("a", 1),
    lambda: method(),
    lambda: method(1),
    lambda: item(1)(),
    lambda: attr("a")(1, 2),
    lambda: method("a")(1, 2, 3),
    lambda: (item(1, "a"), attr("a.b", "c"), method("m", 1, "x", key=2)),
    lambda: operator.call(max, 1, 2, key=lambda value: -value),
):
    show(call)
for getter, value in ((item(1), "ab"), (attr("size"), tree), (method("split", "b", maxsplit=1), "abcb")):
    print(pickle.loads(pickle.dumps(getter))(value), copy.copy(getter)(value), copy.deepcopy(getter))
