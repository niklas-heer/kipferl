# behaviour: builtins.setattr.ignores-the-result-of-the-hook
# behaviour: builtins.delattr.ignores-the-result-of-the-hook
class Hooks:
    def __setattr__(self, name, value):
        return "set"

    def __delattr__(self, name):
        return "deleted"


class Setter:
    calls = 0

    @property
    def size(self):
        return self.calls

    @size.setter
    def size(self, value):
        self.calls += value
        return "property set"

    @size.deleter
    def size(self):
        self.calls += 1
        return "property deleted"


for thing in (Hooks(), Setter()):
    print(setattr(thing, "size", 10), delattr(thing, "size"))
print(thing.size)
print(Hooks().__setattr__("size", 1), object.__setattr__(Hooks(), "size", 1))
