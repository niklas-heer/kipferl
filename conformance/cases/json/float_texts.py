# behaviour: json.dumps.writes-the-shortest-text-of-a-float
import json

print(json.dumps([2.0**-25, 2.0**-44, -(2.0**-24), 0.1, 1.0, -0.0, 1e15, 1e16, 1.5e300, 5e-324, 0.0001, 0.00001, 1200.0, -1234.5, 0.1 + 0.2]))
print(json.dumps({2.0**-25: "tie", 1e22: "exact", 9007199254740993.0: "even"}))
