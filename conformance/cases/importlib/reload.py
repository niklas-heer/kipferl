# behaviour: importlib.reload.runs-the-module-again
# file: counter.py "from history import loads\n\nloads.append(len(loads))\ncount = len(loads)\n"
# file: history.py "loads = []\n"
import importlib

import counter

print(counter.count)
print(importlib.reload(module=counter) is counter, counter.count)
print(importlib.reload(counter) is counter, counter.count)
for arguments in (), (5,), ("counter",):
    try:
        importlib.reload(*arguments)
    except TypeError as error:
        print(error)
