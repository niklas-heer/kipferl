# behaviour: random.seed.gives-the-same-numbers-as-cpython
import random

random.seed(42)
print([random.random() for _ in range(3)])
random.seed(42)
print([random.randint(1, 6) for _ in range(5)], random.randrange(100), random.getrandbits(16))
random.seed(42)
values = list(range(8))
random.shuffle(values)
print(values, random.choice(["a", "b", "c", "d"]), random.sample(values, 3), random.uniform(1, 2))
