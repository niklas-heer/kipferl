# behaviour: json.dump.writes-to-a-file
# behaviour: json.load.reads-from-a-file
# known-failure: bytes() cannot convert a str or bytes-like value, so json.load() rejects a binary file
# known-signature: TypeError: bytes() argument must be a list or tuple
import io
import json

with open("data.json", "w", encoding="utf-8") as stream:
    print(json.dump({"a": [1, "é"]}, stream, ensure_ascii=False, indent=2))
with open("data.json", encoding="utf-8") as stream:
    print(repr(stream.read()))
with open("data.json", encoding="utf-8") as stream:
    print(json.load(stream))
with open("data.json", "rb") as stream:
    print(json.load(stream))
partial = io.StringIO()
try:
    json.dump({"a": [1, 2, {3}]}, partial)
except TypeError as error:
    print(error, repr(partial.getvalue()))
