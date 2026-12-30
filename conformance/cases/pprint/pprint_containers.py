# behaviour: pprint.pprint.wraps-containers
# profiles: full
from pprint import pprint

data = {
    "name": "Ada",
    "tags": ["maths", "engines", "poetry", "notes on the analytical engine"],
    "born": {"year": 1815, "place": "London, Great Britain"},
    "n": None,
}
pprint(data)
pprint(data, width=40)
pprint(data, indent=4, width=60)
pprint(data, depth=1)
pprint(data, sort_dicts=False, width=50)
pprint(list(range(60)))
pprint(list(range(60)), compact=True)
pprint(tuple(range(40)), compact=True, width=30)
pprint([(1,), (), [], {}, set(), "", ("a" * 50, "b" * 50)])
pprint({"b": 1, "a": 2, 3: 4, None: 5, (1, 2): 6})
pprint({"x" * 30, "y" * 30, "z" * 30})
pprint(frozenset({"x" * 30, "y" * 30, "z" * 30}))
pprint([[[[]]], [1, [2, [3]]]], depth=2)
