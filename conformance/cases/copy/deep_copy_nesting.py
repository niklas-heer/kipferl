# behaviour: copy.deepcopy.deeply-nested-list
import copy

deep = []
for _ in range(10000):
    deep = [[[[[[[[[[deep]]]]]]]]]]
try:
    copy.deepcopy(deep)
except RecursionError as error:
    print(type(error).__name__)

small = []
for _ in range(100):
    small = [small]
print(copy.deepcopy(small) == small)
