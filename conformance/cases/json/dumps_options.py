# behaviour: json.dumps.formats-every-option
# behaviour: json.dumps.escapes-text
import json

data = {"b": [1, 2.0, True, None], "a": {}, "é": "ü\n\t\"\\/\x07😀", "list": [], "nested": {"x": [{"y": []}]}}
print(json.dumps(data))
print(json.dumps(data, ensure_ascii=False))
print(json.dumps(data, indent=2))
print(json.dumps(data, indent="\t", sort_keys=True))
print(json.dumps(data, indent=0))
print(json.dumps(data, separators=(",", ":")))
print(json.dumps(data, indent=1, separators=(" ,", " :")))
print(json.dumps((1, 2, (3,))), json.dumps("text"), json.dumps(None), json.dumps(1.5), json.dumps([]))
print(json.dumps({"b": 1, "a": 2, "C": 3, "é": 4, "z": 5}, sort_keys=True))
