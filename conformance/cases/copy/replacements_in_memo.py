# behaviour: copy.deepcopy.uses-a-replacement-from-the-memo-for-any-value
# behaviour: copy.deepcopy.accepts-any-mapping-as-memo
# behaviour: copy.deepcopy.writes-the-memo-in-order
import copy


old = "old"
print(copy.deepcopy([old], {id(old): "new"}), copy.deepcopy({old: old}, {id(old): "new"}))
for value in (
    "text " * 20, 5, 1.5, True, None, b"bytes" * 20, int, len, range(3), 1 + 2j, (), property(), ..., 2**40,
    (1, 2), [1], frozenset({1}), [].append,
):
    print(type(value).__name__, copy.deepcopy(value, {id(value): "new"}), copy.deepcopy([value], {id(value): "new"}))

# None is a replacement too.
value = [1]
print(copy.deepcopy(value, {id(value): None}))


class Announces:
    """A hook that puts a replacement for a value that comes later."""

    def __deepcopy__(self, memo):
        memo[id(later)] = "replaced"
        return self


later = "a value that comes later"
print(copy.deepcopy([Announces(), later])[1])


class Memo:
    def __init__(self):
        self.values = {}

    def get(self, key, default=None):
        print("get", key in self.values)
        return self.values.get(key, default)

    def __getitem__(self, key):
        print("getitem", key in self.values)
        return self.values[key]

    def __setitem__(self, key, value):
        print("set", key in self.values, value)
        self.values[key] = value


print(copy.deepcopy([1, [2]], Memo()))

for memo in (5, [], "text"):
    try:
        copy.deepcopy([1], memo)
    except Exception as error:
        print(type(error).__name__, error)
