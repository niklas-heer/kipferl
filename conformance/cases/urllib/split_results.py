# behaviour: urllib.parse.urlsplit.leaves-the-parameters-in-the-path
# behaviour: urllib.parse.SplitResult.knows-user-host-and-port
# behaviour: urllib.parse.SplitResult.geturl.rebuilds-the-address
# behaviour: urllib.parse.urlunsplit.takes-five-parts
from urllib.parse import SplitResult, urlsplit, urlunsplit

for url in (
    "https://user:pa:ss@Example.COM:8443/a;x/b;y?q=1#top", "http://@h/", "http://h:/", "//net/path", "path?q", "mailto:a@b.c",
    "http://[FE80::1%25eth0]:80/", "HTTP://h/a\tb\n", "http://h?a#b?c", "",
):
    parts = urlsplit(url)
    print(parts, isinstance(parts, SplitResult))
    print(repr(parts.username), repr(parts.password), repr(parts.hostname), parts.port, repr(parts.geturl()))
parts = urlsplit("http://h/p?q", allow_fragments=False)
print(parts._replace(scheme="ftp", path="/other").geturl(), parts == ("http", "h", "/p", "q", ""), parts[1:3], parts._asdict())
print(urlunsplit(("http", "h", "p", "q", "f")), urlunsplit(["", "", "//x", "", ""]), urlsplit("//h/p", scheme="https"))
for url in ("http://h:99999/", "http://h:ab/"):
    try:
        print(urlsplit(url).port)
    except ValueError as error:
        print(type(error).__name__, error.args)
for url in ("http://[::1", "http://[1.2.3.4]/", "http://[zz]/", "http://x[::1]/", "http://ex\uff0fample.com/"):
    try:
        print(urlsplit(url))
    except ValueError as error:
        print(type(error).__name__, error.args)
