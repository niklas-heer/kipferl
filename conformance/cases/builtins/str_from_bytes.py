# behaviour: builtins.str.decodes-bytes-with-keywords
# behaviour: builtins.str.names-the-wrong-argument
print(str(b"caf\xc3\xa9", encoding="utf-8"), str(bytearray(b"ab"), encoding="ascii"), str(object=b"ab", encoding="utf-8"), str(b"ab", errors="strict"))
print(str(b"a\xffb", "ascii", "ignore"), str(b"a\xffb", errors="replace", encoding="ascii"), str(b"a\xffb", "latin-1"), str(object=5), repr(str(encoding="utf-8")))
options = {"encoding": "ascii", "errors": "ignore"}
print(str(b"a\xffb", **options), str(*[b"ab"], **{"encoding": "utf-8"}), [str(name, encoding="ascii") for name in (b"x", b"y")])
calls = [
    lambda: str(5, encoding="utf-8"),
    lambda: str("a", "utf-8"),
    lambda: str(b"a", 5),
    lambda: str(b"a", None),
    lambda: str(b"a", errors=5),
    lambda: str(b"a", foo=1),
    lambda: str(b"a", "utf-8", encoding="utf-8"),
    lambda: str(b"a", "utf-8", "strict", foo=1),
    lambda: str(b"\xff", encoding="utf-8"),
    lambda: str(b"a", encoding="no-such-codec"),
]
for call in calls:
    try:
        print(call())
    except (TypeError, ValueError, LookupError) as error:
        print(type(error).__name__, error)
