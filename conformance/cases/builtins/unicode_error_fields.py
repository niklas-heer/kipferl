# behaviour: builtins.UnicodeDecodeError.fields-and-text
# behaviour: builtins.UnicodeEncodeError.fields-and-text
# behaviour: builtins.UnicodeTranslateError.fields-and-text


def show(error):
    print(type(error).__name__, error.args)
    if not isinstance(error, UnicodeTranslateError):
        print(" ", error.encoding)
    print(" ", error.object, error.start, error.end, error.reason)
    print(" ", error)


show(UnicodeDecodeError("utf-8", b"ab\xff", 2, 3, "invalid start byte"))
show(UnicodeDecodeError("utf-8", b"ab\xff\xfe", 2, 4, "invalid bytes"))
show(UnicodeEncodeError("ascii", "gr\u00fcn", 2, 3, "ordinal not in range(128)"))
show(UnicodeEncodeError("ascii", "\u00fc\u2603\U0001f600", 0, 3, "ordinal not in range(128)"))
show(UnicodeTranslateError("a\u2603b", 1, 2, "no translation"))

for work in (lambda: b"abc\xc3".decode(), lambda: "\u20ac 5".encode("latin-1"), lambda: "\u00fc".encode("ascii")):
    try:
        work()
    except UnicodeError as error:
        show(error)

error = UnicodeDecodeError("utf-8", b"ab\xff", 2, 3, "invalid start byte")
error.reason = "my reason"
error.start = 1
show(error)

for kind, given in ((UnicodeDecodeError, ("utf-8",)), (UnicodeDecodeError, ("utf-8", "text", 0, 1, "x"))):
    try:
        kind(*given)
    except TypeError as wrong:
        print("TypeError", wrong)
