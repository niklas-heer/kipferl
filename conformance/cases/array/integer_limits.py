# behaviour: array.array.rejects-integers-that-do-not-fit
from array import array


def failure(action):
    try:
        print("accepted", action())
    except (OverflowError, TypeError) as error:
        print(type(error).__name__, error)


def store(items, value):
    items[0] = value
    return items


limits = {
    "b": (-(2**7), 2**7 - 1), "B": (0, 2**8 - 1),
    "h": (-(2**15), 2**15 - 1), "H": (0, 2**16 - 1),
    "i": (-(2**31), 2**31 - 1), "I": (0, 2**32 - 1),
}
for typecode, (low, high) in limits.items():
    print(array(typecode, [low, high]))
    for value in (low - 1, high + 1, 2**62, -(2**62)):
        failure(lambda: array(typecode, [value]))
    for value in (low - 1, high + 1):
        items = array(typecode, [1])
        failure(lambda: items.append(value))
        failure(lambda: items.extend([value]))
        failure(lambda: items.insert(0, value))
        failure(lambda: store(items, value))
        print(items)
for typecode in "LQ":
    print(array(typecode, [0, 9223372036854775807]))
    failure(lambda: array(typecode, [-1]))
for typecode in "lq":
    print(array(typecode, [-9223372036854775807, 9223372036854775807]))
for value in ("1", 1.5, None, b"a"):
    failure(lambda: array("i", [value]))
    failure(lambda: array("d", [value]))
failure(lambda: array("b", array("i", [300])))
