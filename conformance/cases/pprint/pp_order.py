# behaviour: pprint.pp.keeps-the-order-of-keys
# profiles: full
from pprint import pp

data = {"zebra": 1, "apple": [{"b": number, "a": number} for number in range(4)]}
pp(data)
pp(data, width=30, indent=2)
pp(data, sort_dicts=True, width=30)
