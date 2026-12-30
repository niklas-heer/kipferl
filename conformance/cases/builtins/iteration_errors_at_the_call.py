# behaviour: builtins.zip.refuses-a-value-that-is-not-iterable-at-the-call
# behaviour: builtins.enumerate.refuses-a-value-that-is-not-iterable-at-the-call
# behaviour: builtins.enumerate.needs-an-index-as-the-start
class Two:
    def __index__(self):
        return 2


class Loud:
    def __iter__(self):
        print("iter")
        return iter([1, 2])


calls = [
    lambda: zip(5),
    lambda: zip([1], None),
    lambda: enumerate(5),
    lambda: enumerate(iterable=None, start=2),
    lambda: enumerate([1], "a"),
    lambda: enumerate([1], 2.5),
    lambda: enumerate([1], None),
    lambda: map(abs, 5),
    lambda: filter(None, 5),
]
for call in calls:
    try:
        call()
    except TypeError as error:
        print(error)
pairs = zip(Loud(), "ab")
print("made", list(pairs), list(pairs), list(zip()), list(zip([1, 2], [3])))
pairs = enumerate(Loud(), start=Two())
print("made", next(pairs), list(pairs), list(enumerate("a", True)), list(enumerate("ab", -1)))
