# behaviour: json.JSONEncoder.can-be-subclassed
import json


class Pair:
    def __init__(self, left, right):
        self.left = left
        self.right = right


class Encoder(json.JSONEncoder):
    def default(self, value):
        if isinstance(value, Pair):
            return [value.left, value.right]
        return super().default(value)


print(json.dumps({"z": Pair(1.0, 2)}, cls=Encoder))
print(json.dumps({"z": Pair(1.0, 2)}, cls=Encoder, indent=2, sort_keys=True))
print(Encoder(separators=(",", ":")).encode([Pair(0, 1), "é"]))
print("".join(json.JSONEncoder(indent=1).iterencode([1, {"a": 2}])))
try:
    json.dumps({1, 2}, cls=Encoder)
except TypeError as error:
    print(error)
encoder = json.JSONEncoder(ensure_ascii=False, sort_keys=True)
print(encoder.item_separator, encoder.key_separator, encoder.ensure_ascii, encoder.encode({"ü": "é", "a": 1}))
