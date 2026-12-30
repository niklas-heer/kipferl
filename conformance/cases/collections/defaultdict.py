# behaviour: collections.defaultdict.creates-missing-values
from collections import defaultdict

groups = defaultdict(list)
for word in ("apple", "avocado", "banana"):
    groups[word[0]].append(word)
print(groups, dict(groups), groups["c"], "d" in groups, groups.get("d"), len(groups))
counts = defaultdict(int, a=1)
counts["a"] += 1
counts["b"] += 1
print(sorted(counts.items()), counts.default_factory, repr(defaultdict(None, {1: 2})))
tree = defaultdict(lambda: defaultdict(int))
tree["x"]["y"] += 3
print(tree["x"]["y"], isinstance(tree, dict), groups == {"a": ["apple", "avocado"], "b": ["banana"], "c": []})
print(counts.copy(), counts | {"z": 1}, list(counts), counts.setdefault("q", 7), counts.pop("q"))
try:
    defaultdict()["key"]
except KeyError as error:
    print(repr(error))
try:
    defaultdict(5)
except TypeError as error:
    print(error)
