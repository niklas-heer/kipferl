# behaviour: functools.total_ordering.fills-in-comparisons
from functools import cmp_to_key, total_ordering
from operator import sub


@total_ordering
class Version:
    def __init__(self, text):
        self.parts = tuple([int(part) for part in text.split(".")])

    def __eq__(self, other):
        return self.parts == other.parts

    def __lt__(self, other):
        return self.parts < other.parts

    def __repr__(self):
        return ".".join([str(part) for part in self.parts])


old, new = Version("1.9"), Version("1.10")
print(old < new, old <= new, old > new, old >= new, old == new, old != new, old <= Version("1.9"))
print(sorted([new, old, Version("0.1")]), max(old, new), min(old, new))
print(sorted([3, 1, 2], key=cmp_to_key(sub)))
print(cmp_to_key(sub)(3) > cmp_to_key(sub)(2), cmp_to_key(sub)(3) == cmp_to_key(sub)(3))


class Empty:
    pass


try:
    total_ordering(Empty)
except ValueError as error:
    print(error)
