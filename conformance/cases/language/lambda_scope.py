# behaviour: syntax.Lambda.reads-names-when-it-is-called
# behaviour: syntax.Lambda.takes-every-kind-of-parameter
# behaviour: syntax.Global.binds-the-name-of-the-module
# behaviour: syntax.Delete.removes-names-items-and-attributes
def counters():
    late = [lambda: number for number in range(3)]
    early = [lambda number=number: number for number in range(3)]
    return [f() for f in late], [f() for f in early]


print(counters())
print((lambda a, b=2, *rest, c=3, **more: (a, b, rest, c, more))(1, 5, 6, c=7, d=8))
print(sorted(["bb", "a", "ccc"], key=lambda text: -len(text)), (lambda: None)(), (lambda *a: a)(*"xy"))
one = lambda: 1
print(one.__name__, one())
total = 1


def add(amount):
    global total, created
    total += amount
    created = "by a function"


add(4)
print(total, created)


def shadow():
    total = "local"
    return total


print(shadow(), total)
values = {"a": 1, "b": 2}
rows = [1, 2, 3, 4]


class Holder:
    kind = "class"

    def __init__(self):
        self.kind = "object"


holder = Holder()
del values["a"], rows[0], holder.kind
print(values, rows, holder.kind)
del total, created
for action in (lambda: total, lambda: rows.__delitem__(9), lambda: values.pop("a")):
    try:
        action()
    except (NameError, IndexError, KeyError) as error:
        print(type(error).__name__, error)
