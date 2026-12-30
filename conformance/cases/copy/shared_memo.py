# behaviour: copy.deepcopy.memo-is-shared-between-calls
import copy

shared = [1]
memo = {}
first = copy.deepcopy([shared, shared], memo)
second = copy.deepcopy({"key": shared}, memo)
print(first, first[0] is first[1], first[0] is shared)
print(second, second["key"] is first[0])
loop = []
loop.append(loop)
again = copy.deepcopy(loop)
print(again[0] is again, again is loop)
