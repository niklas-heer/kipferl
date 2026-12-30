# behaviour: random.sample.counts-repeated-items
# behaviour: random.shuffle.takes-its-argument-by-name
import random

random.seed(42)
for _ in range(5):
    print(random.sample(["red", "blue", "green"], counts=[4, 0, 2], k=5), random.sample("abc", k=3, counts=(1000, 2000, 5)), random.sample(range(3), 2))
print(random.sample([], counts=[], k=0), random.sample("xy", 4, counts=[2, 2]))
items = list(range(10))
random.shuffle(x=items)
print(items)
for population, counts, k in (("ab", [1], 1), ("ab", [1, -2], 1), ("ab", [1.0, 2.0], 1), ("ab", [1, 1], 3), ("ab", ["x", "y"], 1)):
    try:
        print(random.sample(population, k, counts=counts))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
