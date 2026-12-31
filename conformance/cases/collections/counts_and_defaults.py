# behaviour: collections.Counter.items.keeps-the-order-of-first-meeting
# behaviour: collections.Counter.keys.works-like-a-set
# behaviour: collections.defaultdict.get.does-not-make-a-value
# behaviour: collections.defaultdict.values.shows-the-made-values
from collections import Counter, defaultdict

seen = Counter("banana")
print(list(seen.items()), sorted(seen.items(), key=lambda pair: (-pair[1], pair[0])), list(seen.keys()), seen.keys() & {"a", "z"})
seen["z"] += 0
seen["b"] -= 5
print(seen.items(), "z" in seen.keys(), len(seen.keys()))
groups = defaultdict(list)
print(groups.get("a"), groups.get("a", 5), len(groups), list(groups.values()))
groups["a"].append(1)
groups["b"]
print(groups.get("a"), list(groups.values()), groups)
view = groups.values()
groups["c"].append(3)
print(len(view), [len(value) for value in view])
