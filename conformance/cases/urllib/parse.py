# behaviour: urllib.parse.urlparse.splits-every-part
# behaviour: urllib.parse.urljoin.resolves-relative-references
# behaviour: urllib.parse.unquote.keeps-plus-signs
# behaviour: urllib.parse.urlencode.honours-its-options
from urllib.parse import quote, quote_plus, unquote, unquote_plus, urlencode, urljoin, urlparse, urlunparse

for url in (
    "http://u:p@h.com:80/a/b;p?q=1#f", "mailto:a@b.c", "//h/p", "HTTP://H/p", "/p?a://b", "http://h?q#f?", "http://h/;p",
    "http://h/a;b/c", "a:b", "1a:b", "", " http://h/\n", "file:///etc/x", "http://[::1]:80/", "x;y", "tel:+1;ext=2", "http://h\u00fc/\u00e4/b;\u00f6?\u00fc#z",
):
    parts = urlparse(url)
    print(repr(url), tuple(parts), urlunparse(parts))
print(tuple(urlparse("p#f", allow_fragments=False)), tuple(urlparse("h/p", scheme="x")))
print(urlunparse(("http", "h", "p", "", "q", "")), urlunparse(("", "h", "/p", "", "", "")), urlunparse(("mailto", "", "a@b", "", "", "")))
try:
    urlparse("http://[::1/")
except ValueError as error:
    print(error)
for base in ("http://h/a/b", "http://h/a/b/?z#y", "http://h", "", "mailto:x", "a/b/c"):
    joined = [
        urljoin(base, url)
        for url in ("c", "../c", "../../../c", "/c?x=1", "?q", "#f", "./c/../d", "//k/x", "", "mailto:y", "http:c", ".", "..", "c//d")
    ]
    print(repr(base), joined)
print(unquote("a+b%20c"), unquote("%zz%2"), unquote("%C3%BC"), unquote("%ff"), unquote_plus("a+b%2B"))
print(quote("a b/\u00fc~+"), quote("a/b", safe=""), quote(b"a\xff"), quote_plus("a b/+"), quote_plus("a b/", "/"))
print(urlencode({"a": [1, 2]}), urlencode({"a": [1, 2], "b": "xy", "c": ()}, doseq=True), urlencode({"a b": "c/d&"}))
print(urlencode({"a": "b/c"}, safe="/"), urlencode([("a", 1), ("a", 2)]), urlencode({"a": "b c"}, quote_via=quote))
print(urlencode({"a": b"\xff", "b": None}))
