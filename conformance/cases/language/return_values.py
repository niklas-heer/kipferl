# behaviour: syntax.Return.leaves-loops-and-gives-none-without-a-value
# behaviour: syntax.Return.packs-several-values
# behaviour: syntax.Expr.is-evaluated-and-its-value-dropped
# behaviour: syntax.FunctionDef.defaults-are-made-once
def find(rows, wanted):
    for number, row in enumerate(rows):
        for column, value in enumerate(row):
            if value == wanted:
                return number, column
    return


def nothing():
    pass


def grow(item, seen=[]):
    seen.append(item)
    return seen


print(find([[1, 2], [3, 4]], 4), find([[1]], 9), nothing())
grow(1)
print(grow(2), grow(3) is grow.__defaults__[0])


def pair():
    return 1, *"ab"


print(pair())
log = []
log.append("called")
"a text that nobody uses"
[log.append(number) for number in range(3)]
log and log.append("short circuit")
print(log)
try:
    log.missing
except AttributeError as error:
    print(type(error).__name__, error)


def options(a, b=2, *rest, c, d=4, **more):
    return a, b, rest, c, d, more


print(options(1, c=3), options(1, 5, 6, 7, c=8, z=9))
for call in (lambda: options(1), lambda: options(c=1), lambda: options(1, a=2, c=3)):
    try:
        print(call())
    except TypeError as error:
        print(type(error).__name__, error)
