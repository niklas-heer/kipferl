# behaviour: collections.Counter.counts-ranks-and-combines
from collections import Counter

words = Counter("the cat and the dog and the bird".split())
print(words, words["the"], words["fish"], "fish" in words, len(words), words.total())
print(words.most_common(2), words.most_common(), words.most_common(0))
print(Counter("ba").most_common(1), Counter("banana"), Counter(a=3, b=0), Counter({"x": 2}))
words.update(["cat", "cat"])
words.update({"dog": 5}, bird=1)
print(words, sorted(words.elements()))
words.subtract(["cat", "emu"])
print(words, dict(words))
left, right = Counter(a=3, b=1), Counter(a=1, b=2, c=1)
print(left + right, left - right, left & right, left | right)
print(left == Counter(b=1, a=3), left == {"a": 3, "b": 1}, left <= left + right, Counter(a=0) == Counter())
left += right
left["b"] -= 5
print(left, sorted(left.values()))
del left["missing"]
print(Counter(), repr(left.copy()), [key for key in Counter("hello")], sum(Counter("hello").values()))
