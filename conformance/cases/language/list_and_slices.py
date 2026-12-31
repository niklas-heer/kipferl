# behaviour: syntax.List.is-a-new-object-each-time
# behaviour: syntax.List.unpacks-any-iterable
# behaviour: syntax.Slice.counts-from-both-ends-and-never-fails
# behaviour: syntax.Slice.assigns-and-deletes-a-part
# behaviour: syntax.Dict.later-keys-replace-earlier-ones
# behaviour: syntax.Set.drops-equal-values
def make():
    return []


print(make() is make(), make() == make(), [1, [2, []]], [*"ab", *(1, 2), *{}], [*range(2), "end"])
letters = list("abcdef")
print(letters[1:3], letters[-2:], letters[:-4], letters[4:1], letters[10:], letters[-10:2])
print(letters[::2], letters[::-1], letters[4:0:-2], letters[-1:-4:-1], letters[:] is letters)
print("text"[1:], b"text"[:2], (1, 2, 3)[1:], range(10)[2:8:3])
letters[1:3] = ["X"]
print(letters)
letters[1:1] = "yz"
print(letters)
letters[::2] = [0] * len(letters[::2])
print(letters)
del letters[-2:]
print(letters)
try:
    letters[::2] = [1]
except ValueError as error:
    print(error)
try:
    letters[::0]
except ValueError as error:
    print(error)
try:
    letters["a":]
except TypeError as error:
    print(error)


class Show:
    def __getitem__(self, key):
        return key


print(Show()[1:2], Show()[:], Show()[::3, "a"], Show()[1:2].stop)
base = {"a": 1, "b": 2}
print({**base, "b": 3, "c": 4}, {"b": 0, **base}, {1: "int", 1.0: "float", True: "bool"})
print(sorted({3, 1, 3, 2, 1.0}), len({"a", *"ab"}), {1} == {1, 1.0})
try:
    {[1]: 2}
except TypeError as error:
    print(error)
