# behaviour: urllib.parse.quote_from_bytes.keeps-only-safe-characters
# behaviour: urllib.parse.unquote_to_bytes.returns-the-raw-bytes
# behaviour: urllib.parse.quote.takes-an-encoding
# behaviour: urllib.parse.unquote.takes-an-encoding
from urllib.parse import quote, quote_from_bytes, unquote, unquote_plus, unquote_to_bytes

print(quote_from_bytes(b"a b/\xff~"), quote_from_bytes(bytearray(b"a/b"), safe=""), quote_from_bytes(b"\xff", safe=b"\xff"), repr(quote_from_bytes(b"")))
print(unquote_to_bytes("%41%zz%ff\u00e4"), unquote_to_bytes(b"a%20b"), unquote_to_bytes(""))
print(quote("\u00e4 b", encoding="latin-1"), quote("\u20ac", encoding="ascii", errors="replace"), quote("a?b&c", safe="?&"))
print(unquote("%E4", "latin-1"), unquote("\u20ac%E2%82%AC"), unquote(b"%C3%A4"), unquote_plus("a+%E4", encoding="latin-1"), unquote("%ff", errors="ignore") == "")
for call in (lambda: quote(b"a", encoding="utf-8"), lambda: quote(None), lambda: quote_from_bytes("a"), lambda: unquote("%ff", errors="strict"), lambda: unquote(None)):
    try:
        print(call())
    except Exception as error:
        print(type(error).__name__, error)
