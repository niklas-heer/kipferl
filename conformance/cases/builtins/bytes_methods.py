# behaviour: builtins.bytes.has-the-search-and-split-methods
# behaviour: builtins.bytearray.has-the-search-and-split-methods
for kind in (bytes, bytearray):
    line = kind(b" key: a,b,,c\r\n")
    print(line.strip(), line.lstrip(b" k"), line.rstrip(), line.strip(None))
    print(line.split(b","), line.split(b",", 1), line.rsplit(b",", 1), line.split(), line.rsplit(None, 1))
    print(line.split(sep=bytearray(b":"), maxsplit=5), kind(b"").split(), kind(b"").split(b","))
    print(line.find(b"a"), line.find(44), line.find(b",", -5), line.rfind(b","), line.find(b"zz"), line.find(b"", 99))
    print(line.index(b","), line.rindex(44), line.count(b","), line.count(b""), line.count(b",", 0, 9))
    print(line.replace(b",", b";"), line.replace(b",", b"", 2), kind(b"ab").replace(b"", b"-"), line.replace(b"q", b"r"))
    print(line.startswith(b" key"), line.endswith((b"x", b"\n")), line.startswith(b"key", 1), line.endswith(b""))
    print(line.partition(b": "), line.rpartition(b","), line.partition(b"zz"), line.rpartition(b"zz"))
    print(kind(b"a\nb\r\nc\rd\x0be").splitlines(), kind(b"a\n\nb\n").splitlines(keepends=True))
    print(kind(b"-").join([b"a", bytearray(b"b"), b"c"]), kind(b"").join(iter([b"x", b"y"])), kind(b",").join([]))
    print(line.removeprefix(b" key"), line.removesuffix(b"\r\n"), line.removeprefix(b"x"))
    print(b"a," in line, 44 in line, bytearray(b"zz") in line, line + bytearray(b"!"), line * 2)
    print(kind(b"abc") < b"abd", kind(b"abc") >= bytearray(b"ab"), sorted([b"b", kind(b"a")]))
