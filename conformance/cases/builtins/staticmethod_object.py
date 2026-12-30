# behaviour: builtins.staticmethod.can-be-called-in-the-class-body
class Table:
    @staticmethod
    def double(value, *, extra=0):
        "Twice the value."
        return value * 2 + extra

    size = double(4, extra=1)
    actions = {"double": double}


print(Table.size, Table.actions["double"](5), Table.double(6), Table().double(7))
wrapped = Table.actions["double"]
print(wrapped.__name__, wrapped.__doc__, wrapped.__func__ is Table.double, wrapped.__wrapped__ is Table.double)
print(callable(wrapped), callable(classmethod(len)), staticmethod(max)(*range(300)))
for attempt in [lambda: classmethod(len)(), lambda: staticmethod(), lambda: staticmethod(5)()]:
    try:
        attempt()
    except TypeError as error:
        print(error)
