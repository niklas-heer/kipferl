# behaviour: builtins.str.encode.encodings-and-errors
text = "ä€😀a"
print(text.encode(), text.encode("utf-8"), text.encode(encoding="UTF8"), text.encode("utf-16-le"), text.encode("utf-8", "strict"))
print("ä".encode("latin-1"), "a".encode("ascii"), text.encode("ascii", "ignore"), text.encode("latin-1", errors="replace"), text.encode("ascii", "backslashreplace"))
for encoding in ["ascii", "latin-1", "no-such-encoding"]:
    try:
        text.encode(encoding)
    except (UnicodeEncodeError, LookupError) as error:
        print(type(error).__name__, error)
try:
    text.encode("ascii")
except UnicodeEncodeError as error:
    print(error.encoding, error.object, error.start, error.end, error.reason, isinstance(error, ValueError))
