# behaviour: urllib.parse.urlsplit.keeps-bytes-as-bytes
# behaviour: urllib.parse.urlparse.rejects-a-mix-of-text-and-bytes
from urllib.parse import urljoin, urlparse, urlsplit

parts = urlsplit(b"http://me:pw@H:81/p?q=1#f")
print(parts, parts.username, parts.hostname, parts.port, parts.geturl())
print(parts.decode(), parts.decode().encode() == parts, urljoin(b"http://a/b", b"c"))
for call in (lambda: urlparse("a", b"http"), lambda: urljoin(b"http://a/b", "c")):
    try:
        print(call())
    except TypeError as error:
        print(type(error).__name__, error.args)
