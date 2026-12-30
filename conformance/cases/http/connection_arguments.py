# behaviour: http.client.HTTPConnection.keeps-its-arguments
# behaviour: http.client.HTTPSConnection.keeps-its-arguments
# profiles: full
import http.client

for connection in (
    http.client.HTTPConnection("example.org"), http.client.HTTPConnection("example.org:8080"), http.client.HTTPConnection("[::1]:81", blocksize=5),
    http.client.HTTPConnection("[::1]"), http.client.HTTPConnection("example.org:", None, 3), http.client.HTTPConnection("example.org", 82, 1.5, None, 4096),
    http.client.HTTPConnection("example.org", source_address=None), http.client.HTTPSConnection("example.org"),
    http.client.HTTPSConnection("example.org", 444, timeout=2, source_address=None, context=None, blocksize=7),
):
    print(type(connection).__name__, connection.host, connection.port, connection.source_address, connection.blocksize)
print(http.client.HTTPConnection("example.org", timeout=2).timeout, http.client.HTTPSConnection("example.org", timeout=0.5).timeout)
try:
    http.client.HTTPConnection("example.org:x")
except http.client.InvalidURL as error:
    print(error)
try:
    http.client.HTTPSConnection("example.org", 443, 5)
except TypeError as error:
    print(type(error).__name__)
