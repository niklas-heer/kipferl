# behaviour: urllib.request.urlopen.reads-a-data-url
# behaviour: urllib.request.Request.get_method.follows-the-body
# profiles: full
# known-failure: the urllib.request module does not exist
# known-signature: ModuleNotFoundError: No module named 'urllib.request'
# known-about: urllib.request, urllib.request.urlopen, urllib.request.Request.get_method
import urllib.request

with urllib.request.urlopen("data:text/plain;charset=utf-8,hello%20there") as response:
    print(response.read(), response.headers["content-type"])
plain = urllib.request.Request("http://localhost/x?y=1", headers={"User-Agent": "test"})
body = urllib.request.Request("http://localhost/x", data=b"a=1")
print(plain.get_method(), body.get_method(), plain.full_url, plain.host, plain.header_items())
