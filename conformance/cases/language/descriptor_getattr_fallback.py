# behaviour: syntax.Attribute.getattr-method-runs-after-attribute-errors-only
class Failing:
    def __get__(self, owner, owner_type=None):
        raise AttributeError("from __get__")

    def __set__(self, owner, value):
        raise LookupError(value)


class Box:
    failing = Failing()
    plain = 1

    @property
    def missing(self):
        raise AttributeError("from the property")

    @property
    def broken(self):
        raise KeyError("broken")

    def __getattr__(self, name):
        if name == "unknown":
            raise AttributeError("nothing here")
        return "fallback for " + name


box = Box()
print(box.failing, box.missing, box.other, box.plain)
for action in (lambda: box.broken, lambda: Box.failing, lambda: setattr(box, "failing", 1), lambda: box.unknown):
    try:
        action()
    except (LookupError, AttributeError) as error:
        print(type(error).__name__, error)
