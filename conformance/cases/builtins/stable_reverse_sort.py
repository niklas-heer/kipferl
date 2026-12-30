# behaviour: builtins.sorted.reverse-keeps-the-order-of-ties
from collections import Counter

rows = [("a", 1), ("b", 1), ("c", 2), ("d", 1), ("e", 2)]
print(sorted(rows, key=lambda row: row[1], reverse=True))
print(sorted(rows, key=lambda row: row[1]))
rows.sort(key=lambda row: row[1], reverse=True)
print(rows)
print(sorted([3, 1, 2], reverse=True), sorted([], reverse=True), sorted([2, 1], reverse=0))
print(Counter("ba").most_common(1), Counter("abcabcdd").most_common())
