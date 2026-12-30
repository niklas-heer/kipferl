# behaviour: http.client.HTTPResponse.is-a-file
# behaviour: http.client.HTTPResponse.needs-a-socket
# profiles: full
import http.client
import io

print(issubclass(http.client.HTTPResponse, io.IOBase), issubclass(http.client.HTTPResponse, io.BufferedIOBase))
print(issubclass(http.client.HTTPResponse, io.RawIOBase), issubclass(http.client.HTTPResponse, io.TextIOBase))
try:
    print(http.client.HTTPResponse())
except TypeError as error:
    print(error)
