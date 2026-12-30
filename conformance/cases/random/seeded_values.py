# behaviour: random.seed.gives-the-same-numbers-as-cpython
# known-failure: the generator is seeded differently, so a seed gives other numbers
# known-signature: stdout line 1: expected '[0.6394267984578837, 0.025010755222666936, 0.27502931836911926]', got '[0.3745401188473625, 0.9507143064099162, 0.7319939418114051]'
import random

random.seed(42)
print([random.random() for _ in range(3)])
random.seed(42)
print([random.randint(1, 6) for _ in range(5)], random.randrange(100), random.getrandbits(16))
random.seed(42)
values = list(range(8))
random.shuffle(values)
print(values, random.choice(["a", "b", "c", "d"]), random.sample(values, 3), random.uniform(1, 2))
