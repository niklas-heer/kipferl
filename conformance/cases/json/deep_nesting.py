# behaviour: json.loads.reports-nesting-that-is-too-deep
import json

value = json.loads("[" * 5000 + "]" * 5000)
depth = 0
while value:
    value = value[0]
    depth += 1
print(depth)
for text in ("[" * 100000, '{"a":' * 100000):
    try:
        json.loads(text)
    except RecursionError as error:
        print(error)
