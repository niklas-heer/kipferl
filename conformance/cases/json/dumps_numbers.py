# behaviour: json.dumps.writes-numbers-like-repr
import json

for value in (0, -0.0, 1e15, 1e16, 1e-5, 0.0001, 1.5e300, 0.1 + 0.2, 123456789012345678, 100.0, 5e-07, 1 / 3):
    print(json.dumps(value))
print(json.dumps([float("nan"), float("inf"), -float("inf")]))
for value in (float("nan"), float("inf"), float("-inf")):
    try:
        json.dumps([value], allow_nan=False)
    except ValueError as error:
        print(error)
