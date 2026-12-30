# behaviour: copyreg.__newobj__.makes-an-object-without-init
# behaviour: copyreg.__newobj_ex__.takes-named-arguments
import copyreg


class Point:
    def __new__(cls, *values, **names):
        self = object.__new__(cls)
        self.given = values, names
        return self

    def __init__(self, *values, **names):
        self.called = True


class Slots:
    __slots__ = ("a", "__b", "__dict__")


class Single(Slots):
    __slots__ = "c"


print(copyreg.__newobj__(Point, 1, 2).__dict__, copyreg.__newobj_ex__(Point, (1,), {"b": 2}).__dict__)
for protocol in range(5):
    function, arguments, *rest = Point(1).__reduce_ex__(protocol)
    print(protocol, function.__name__, arguments, rest)
print(Point(1).__reduce_ex__(2)[0] is copyreg.__newobj__, Point(1).__reduce__()[0] is copyreg._reconstructor)
print(copyreg._slotnames(Slots), copyreg._slotnames(Single), copyreg._slotnames(Point))
