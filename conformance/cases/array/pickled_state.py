# behaviour: array.array.has-the-state-of-cpython-in-a-pickle
# behaviour: array._array_reconstructor.reads-every-machine-format
# behaviour: array._array_reconstructor.checks-its-arguments
# behaviour: array.array.copies-are-plain-arrays
import array
import copy
import pickle
import struct


class Named(array.array):
    pass


for code in "bBuhHiIlLqQfd":
    value = array.array(code, "a\u00e9\U0001f600" if code == "u" else [1, 2, 100])
    for protocol in range(6):
        reduced = value.__reduce_ex__(protocol)
        print(code, protocol, reduced[0].__name__, reduced[1][1:], reduced[2])
        print(pickle.loads(pickle.dumps(value, protocol)))
    print(copy.copy(value), copy.deepcopy([value]))

named = Named("i", [1, 2])
named.unit = "m"
for protocol in range(6):
    loaded = pickle.loads(pickle.dumps(named, protocol))
    print(type(loaded).__name__, loaded, loaded.unit)
print(type(copy.copy(named)).__name__, type(copy.deepcopy(named)).__name__)

formats = ("<B", "<b", "<H", ">H", "<h", ">h", "<I", ">I", "<i", ">i", "<Q", ">Q", "<q", ">q", "<f", ">f", "<d", ">d")
for number, (order, kind) in enumerate(formats):
    data = struct.pack(order + "3" + kind, 1, 2, 3)
    print(order + kind, [array._array_reconstructor(array.array, code, number, data) for code in ("fd" if kind in "fd" else "bilqd")])
for number, encoding in ((18, "utf-16-le"), (19, "utf-16-be"), (20, "utf-32-le")):
    print(array._array_reconstructor(array.array, "u", number, "a\u00e9\U0001f600".encode(encoding)))

for arguments in (
    (1, "i", 0, b""), (int, "i", 0, b""), (array.array, "x", 0, b""), (array.array, "i", 22, b""),
    (array.array, "i", -1, b""), (array.array, "i", 0, "a"), (array.array, "i", 9, b"abc"), (array.array, "d", 15, b"abc"),
):
    try:
        array._array_reconstructor(*arguments)
    except Exception as error:
        print(type(error).__name__, error)
