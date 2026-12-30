# behaviour: syntax.Attribute.functions-and-properties-have-a-get-method
def pair(self, *rest):
    return self, rest


class Box:
    @property
    def size(self):
        return 7

    @classmethod
    def name(cls):
        return cls.__name__

    @staticmethod
    def fixed():
        return "fixed"


class Bound:
    def __init__(self, function):
        self.function = function

    def __get__(self, owner, owner_type=None):
        return self.function.__get__(owner, owner_type)


class Uses:
    pair = Bound(pair)

    def __repr__(self):
        return "Uses()"


box, names = Box(), Box.__dict__
print(pair.__get__(3, int)(4), pair.__get__(None, int) is pair, Uses().pair(5), Uses.pair is pair)
print(names["size"].__get__(box, Box), names["size"].__get__(None, Box) is names["size"])
print(names["name"].__get__(box)(), names["name"].__get__(None, Box)(), names["fixed"].__get__(box)())
for method in (lambda: names["size"].__set__(box, 1), lambda: names["size"].__delete__(box)):
    try:
        method()
    except AttributeError as error:
        print(type(error).__name__, error)
