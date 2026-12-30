# behaviour: json.dumps.converts-keys-that-are-not-strings
import json

print(json.dumps({7: "int", 2.5: "float", True: "true", None: "none", False: "false"}))
print(json.dumps({10: 1, 9: 2, 1: 3}, sort_keys=True))
print(json.dumps({(1, 2): "tuple", "kept": 1}, skipkeys=True))
print(json.dumps({(1, 2): "tuple"}, skipkeys=True), json.dumps({(1, 2): "tuple"}, skipkeys=True, indent=1))
for bad in ({(1, 2): 3}, {b"x": 1}):
    try:
        json.dumps(bad)
    except TypeError as error:
        print(error)
try:
    json.dumps({"a": 1, 2: 3}, sort_keys=True)
except TypeError as error:
    print(type(error).__name__)
