# behaviour: pprint.isrecursive.finds-loops
# profiles: full
from pprint import isreadable, isrecursive, pformat, saferepr

loop = [1]
loop.append(loop)
print(isrecursive(loop), isreadable(loop), saferepr(loop)[:23], pformat(loop)[:23])
named = {}
named["self"] = named
print(isrecursive(named), saferepr(named)[:27])
print(isrecursive([1, [2]]), isreadable([1, "a", None]), isreadable([object()]), saferepr({"b": 1, "a": 2}))
