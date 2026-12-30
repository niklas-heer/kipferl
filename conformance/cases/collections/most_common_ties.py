# behaviour: collections.Counter.most_common.ties-keep-first-seen-order
from collections import Counter

print(Counter("ba").most_common(1), Counter("ba").most_common(), Counter("abcbc").most_common(2))
print(Counter("").most_common(1), Counter("aab").most_common(0), Counter("cab").most_common(None))
