# behaviour: collections.Counter.most_common.ties-keep-first-seen-order
# known-failure: most_common() orders equal counts by value, not by first appearance
# known-signature: stdout line 1: expected "[('b', 1)] [('b', 1), ('a', 1)] [('b', 2), ('c', 2)]", got "[('a', 1)] [('a', 1), ('b', 1)] [('c', 2), ('b', 2)]"
from collections import Counter

print(Counter("ba").most_common(1), Counter("ba").most_common(), Counter("abcbc").most_common(2))
print(Counter("").most_common(1), Counter("aab").most_common(0), Counter("cab").most_common(None))
