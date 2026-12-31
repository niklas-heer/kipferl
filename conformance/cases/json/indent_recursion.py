# behaviour: json.dumps.indent-follows-the-recursion-limit
# known-failure: json.dumps with indent stops at 9997 levels, whatever the recursion limit is
# known-signature: stdout line 1: expected 'RecursionError maximum recursion depth exceeded', got '3601 4401'
# known-when: the data is nested deeper than the recursion limit, which is 1,000 unless the program changes it
import json
import sys


def outcome(depth):
    value = 1
    for _ in range(depth):
        value = [value]
    try:
        return len(json.dumps(value, indent=0))
    except RecursionError as error:
        print(type(error).__name__, error)
        return "stopped"


print(outcome(900), outcome(1100))
sys.setrecursionlimit(3000)
print(outcome(1100), outcome(3100))
