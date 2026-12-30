# behaviour: collections.abc.Iterable.recognizes-types-by-their-methods
from collections.abc import (
    Callable,
    Container,
    Hashable,
    Iterable,
    Iterator,
    Mapping,
    MutableMapping,
    MutableSequence,
    Sequence,
    Set,
    Sized,
)


class Bag:
    def __iter__(self):
        return iter(())

    def __len__(self):
        return 0


def generate():
    yield 1


kinds = (Iterable, Iterator, Sized, Container, Hashable, Callable, Sequence, MutableSequence, Mapping, MutableMapping, Set)
for name, value in (
    ("list", []),
    ("tuple", ()),
    ("str", ""),
    ("dict", {}),
    ("set", set()),
    ("int", 1),
    ("None", None),
    ("range", range(3)),
    ("bytes", b""),
    ("bag", Bag()),
    ("generator", generate()),
    ("function", generate),
    ("class", Bag),
    ("iterator", iter([])),
):
    print(name, [kind.__name__ for kind in kinds if isinstance(value, kind)])
print(issubclass(dict, Mapping), issubclass(list, Mapping), len(Bag()), sum(Bag()), list(generate()))
