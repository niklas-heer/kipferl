# behaviour: json.JSONEncoder.iterencode-yields-chunks
import json


class Point:
    def __init__(self, x):
        self.x = x


value = {"a": [1, 2.5, None, "x", True], "b": {}, "c": [], 1: (2, [3]), None: {"d": Point(4)}}
for options in ({}, {"indent": 2}, {"indent": "\t", "separators": (",", ":")}):
    encoder = json.JSONEncoder(default=lambda value: value.__dict__, **options)
    print(list(encoder.iterencode(value)))
    print("".join(encoder.iterencode(value)) == encoder.encode(value))
print(list(json.JSONEncoder(sort_keys=True, skipkeys=True).iterencode({"b": 1, "a": {(1, 2): 3}})))
print(list(json.JSONEncoder().iterencode("text")), list(json.JSONEncoder().iterencode([])))
chunks = json.JSONEncoder().iterencode([1, object])
print(type(chunks).__name__, next(chunks))
loop = [1]
loop.append(loop)
for wrong in ([1, object()], {(1,): 2}, loop):
    seen = []
    try:
        for chunk in json.JSONEncoder().iterencode(wrong):
            seen.append(chunk)
    except (TypeError, ValueError) as error:
        print(seen, type(error).__name__, error)
