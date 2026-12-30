# behaviour: urllib.parse.urlsplit.gives-a-tuple
# behaviour: urllib.parse.urlparse.gives-a-tuple
# behaviour: urllib.parse.urldefrag.gives-a-tuple
import json
from urllib.parse import urldefrag, urlparse, urlsplit

for parse in (urlsplit, urlparse, urldefrag):
    result = parse("http://user@example.org:80/a/b;c?d=1#e")
    plain = tuple(result)
    print(type(result).__name__, isinstance(result, tuple), json.dumps(result), result == plain, hash(result) == hash(plain))
    print(result + ("x",) == plain + ("x",), result[0], result.index("e", 1), result.count("e"), len(result), result < ("z",))
    first, *rest = result
    print(first, rest, type(result[:1]).__name__, result._replace(fragment="new").geturl())
    try:
        print(result.index("e", 0, 1))
    except ValueError as error:
        print(error)
