# behaviour: reprlib.repr.shortens-long-strings-in-the-middle
# behaviour: reprlib.repr.shortens-other-objects
import reprlib

letters = "abcdefghij" * 10
for size in (0, 27, 28, 29, 30, 31, 100):
    print(reprlib.repr(letters[:size]))
print(reprlib.repr("it's " * 20), reprlib.repr("\n\t" * 20), reprlib.repr("ü€" * 30))
print(reprlib.repr(["x" * 50, "y"]), reprlib.repr({"k" * 50: "v" * 50}), reprlib.repr(b"abc" * 30))
print(reprlib.repr(10**18), reprlib.repr(-5), reprlib.repr(True), reprlib.repr(None), reprlib.repr(1.5))


class Long:
    def __repr__(self):
        return "L" * 20 + "R" * 20


class Broken:
    def __repr__(self):
        raise ValueError("no repr")


print(reprlib.repr(Long()), reprlib.repr([Long(), 1]))
print(reprlib.repr(Broken()).split(" at ")[0])
