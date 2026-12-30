# behaviour: random.gauss.gives-the-same-numbers-as-cpython
import random

random.seed(42)
print(random.gauss(10, 2.5), random.gauss(10, 2.5), random.gauss(10, 2.5))
print(random.random(), random.gauss(), random.gauss(sigma=0, mu=4))
random.seed(42)
print(random.gauss(0, 1), random.randint(1, 100))
