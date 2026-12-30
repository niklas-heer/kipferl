# behaviour: copy.deepcopy.memo-is-shared-between-calls
# known-failure: deepcopy() ignores a memo that the caller passes
# known-signature: stdout line 2: expected "{'key': [1]} True", got "{'key': [1]} False"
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
