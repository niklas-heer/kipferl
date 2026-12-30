# behaviour: urllib.parse.urlencode.rejects-text-and-numbers
# behaviour: urllib.parse.urlencode.takes-an-encoding
from urllib.parse import quote, urlencode

for value in ("ab", 5, [1, 2], [["a", 1]]):
    try:
        print(urlencode(value))
    except TypeError as error:
        print(type(error).__name__, error.args)
print(urlencode({"\u00e4": "\u00f6 x"}, encoding="latin-1"), urlencode({"a": ("x y", b"\xff", 3)}, True, quote_via=quote), repr(urlencode("")))
