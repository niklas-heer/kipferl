# behaviour: builtins.bytes.methods-name-the-wrong-argument
# behaviour: builtins.bytearray.methods-name-the-wrong-argument
CALLS = [
    ("split", ","), ("split", b""), ("split", 44), ("rsplit", b""), ("strip", "x"), ("strip", 5),
    ("replace", b"a", "b"), ("replace", "a", b"b"), ("replace", b"a"), ("replace", b"a", b"b", "c"),
    ("find", "a"), ("find", 300), ("find", -1), ("find", 1.5), ("find",), ("index", b"zz"), ("rindex", b"zz"), ("count", "a"),
    ("startswith", "a"), ("startswith", 5), ("startswith", (b"x", "a")), ("endswith", [b"a"]),
    ("partition", b""), ("partition", ","), ("rpartition", b""), ("join", ["a"]), ("join", [b"a", 1]), ("join", 5),
    ("center", 9, "x"), ("center", 9, b"xy"), ("center", "x"), ("zfill", "x"), ("removeprefix", "a"), ("upper", 1),
    ("__contains__", "a"), ("__contains__", 256), ("__add__", "a"), ("__add__", 5),
]
for kind in (bytes, bytearray):
    for name, *arguments in CALLS:
        try:
            print(name, getattr(kind(b"a,b"), name)(*arguments))
        except (TypeError, ValueError) as error:
            print(name, type(error).__name__, error)
