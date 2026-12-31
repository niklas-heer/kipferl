# behaviour: builtins.vars.returns-something-that-works-like-a-dict
# known-failure: vars() and __dict__ give a view of the names that works like a dict but is a class of its own
# known-signature: the output matches, but the claimed symbol gives dict in CPython and object in Kipferl
# known-when: the program checks the type of that view, or uses a key that is not a string
class Options:
    def __init__(self, **options):
        self.__dict__.update(options)
        self.__dict__.update({"level": 1})


class Cyclic:
    def __repr__(self):
        return f"Cyclic({self.__dict__})"


options = Options(name="n", size=2)
names = vars(options)
print(names, str(names), f"{names}", len(names), names.copy())
print(names == {"name": "n", "size": 2, "level": 1}, {"name": "n"} == names, names != {}, names == vars(options))
print(names.pop("size"), names.pop("size", None), names.setdefault("level", 5), names.setdefault("new", 6))
print(options.new, names | {"level": 2}, dict(names), {**names})
names.update([("pair", 7)], more=8)
print(options.pair, options.more)
try:
    names.pop("missing")
except KeyError as error:
    print(type(error).__name__, error)
cyclic = Cyclic()
cyclic.other = cyclic
print(cyclic)
