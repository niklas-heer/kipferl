# behaviour: os.stat.gives-a-tuple
# behaviour: os.statvfs.gives-a-tuple
# behaviour: os.uname.gives-a-tuple
# behaviour: os.times.gives-a-tuple
# behaviour: os.terminal_size.is-a-tuple
import json
import os

for result in (os.stat("/"), os.statvfs("/"), os.uname(), os.times(), os.terminal_size((80, 24))):
    plain = tuple(result)
    copied = type(result)(plain)
    print(type(result).__name__, isinstance(result, tuple), issubclass(type(result), tuple), type(plain).__name__)
    print(json.loads(json.dumps(result)) == list(plain), json.dumps({"key": result}) == json.dumps({"key": plain}))
    print(result == plain, plain == result, result != plain, copied == result, result < plain, result <= plain, plain >= result)
    print(result + (1,) == plain + (1,), (1,) + result == (1,) + plain, type(result + ()).__name__, result * 2 == plain * 2)
    print({plain: "found"}[result], hash(result) == hash(plain), len(result) == len(plain), result[1:] == plain[1:], type(result[:1]).__name__)
    first, *rest = result
    print(first == plain[0], tuple(rest) == plain[1:], plain[0] in result, sorted([result, plain])[0] == plain)

size = os.terminal_size((80, 24))
columns, lines = size
print(size, columns, lines, size > (80, 23), size.index(24), size.count(80), list(reversed(size)))
match size:
    case (wide, 24):
        print("matched", wide)
try:
    print(size + [1])
except TypeError as error:
    print(error)
