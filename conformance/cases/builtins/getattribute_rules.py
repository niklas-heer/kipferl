# behaviour: builtins.object.__getattribute__.special-methods-and-fallback
class Guarded:
    def __init__(self):
        self.value = 1

    def __getattribute__(self, name):
        if name == "secret":
            raise AttributeError("no " + name)
        if name == "shout":
            return str.upper
        return object.__getattribute__(self, name)

    def __getattr__(self, name):
        return "fallback for " + name

    shout = "never seen"

    def method(self):
        return self.value, self.secret

    def __len__(self):
        return 3


guarded = Guarded()
print(guarded.value, guarded.secret, guarded.other, guarded.method(), guarded.shout("a"), len(guarded))
print(object.__getattribute__(guarded, "value"))
try:
    object.__getattribute__(guarded, "other")
except AttributeError as error:
    print(type(error).__name__, error)


class Late:
    value = "plain"


late = Late()
Late.__getattribute__ = lambda self, name: "always " + name
print(late.value)
del Late.__getattribute__
print(late.value)
