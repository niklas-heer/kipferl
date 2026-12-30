# behaviour: urllib.parse.urldefrag.separates-the-fragment
# behaviour: urllib.parse.DefragResult.geturl.joins-both-parts
from urllib.parse import DefragResult, urldefrag

for url in ("http://h/p?q#f#g", "http://h/p", "#only", b"http://h/#f"):
    result = urldefrag(url)
    print(result, result.url, result.fragment, result.geturl())
print(DefragResult("http://h/", "").geturl(), DefragResult("a", "b") == ("a", "b"))
