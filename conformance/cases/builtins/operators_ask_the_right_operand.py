# behaviour: builtins.bytes.operators-ask-the-right-operand
# behaviour: builtins.bytearray.operators-ask-the-right-operand
# behaviour: builtins.list.operators-ask-the-right-operand
# behaviour: builtins.divmod.asks-a-subclass-first


class Collector:
    def __radd__(self, other):
        return ("add", other)

    def __rmul__(self, other):
        return ("mul", other)

    def __eq__(self, other):
        return ("eq", other)

    def __ne__(self, other):
        return ("ne", other)


class Declines:
    def __radd__(self, other):
        print("asked for +")
        return NotImplemented

    def __rmul__(self, other):
        print("asked for *")
        return NotImplemented


class Count(Declines):
    def __index__(self):
        return 2


def report(name, operation):
    try:
        print(name, operation())
    except TypeError as error:
        print(name, "TypeError:", error)


def add_in_place(left, right):
    alias = left
    left += right
    return left, alias


def multiply_in_place(left, right):
    alias = left
    left *= right
    return left, alias


for make in (lambda: bytes([97]), lambda: bytearray(b"a"), lambda: list("a")):
    for right in (Collector(), Declines(), Count(), 1.5, None):
        name = type(right).__name__
        report(name + " +", lambda: make() + right)
        report(name + " *", lambda: make() * right)
        report(name + " +=", lambda: add_in_place(make(), right))
        report(name + " *=", lambda: multiply_in_place(make(), right))
    print(make() == Collector(), make() != Collector())
    print(make() == 5, make() != 5)

report("text on the left", lambda: "a" * b"b")
report("range +=", lambda: add_in_place(range(2), 1))
report("int -", lambda: 1 - "a")


class Base:
    def __add__(self, other):
        return "Base +"

    def __lt__(self, other):
        return "Base <"

    def __gt__(self, other):
        return "Base >"

    def __ne__(self, other):
        return "Base !="

    def __divmod__(self, other):
        return "Base divmod"


class Override(Base):
    def __radd__(self, other):
        return "Override reflected +"

    def __gt__(self, other):
        return "Override >"

    def __eq__(self, other):
        return "Override =="

    def __rdivmod__(self, other):
        return "Override reflected divmod"


class Plain(Base):
    pass


print(Base() + Override(), Base() < Override(), divmod(Base(), Override()))
print(Base() + Plain(), Base() < Plain(), divmod(Base(), Plain()))
print(Override() + Override(), Override() < Override(), Override() + Base())
print(Base() == Override(), Base() != Override(), Override() != Base())
