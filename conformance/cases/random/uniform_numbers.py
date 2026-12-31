# behaviour: random.uniform.stays-between-the-ends
import random

random.seed(7)
print([random.uniform(1, 3) for _ in range(3)], random.uniform(5, 5), random.uniform(3, 1), random.uniform(-0.5, 0.5))
numbers = [random.uniform(10, 20) for _ in range(200)]
print(min(numbers) >= 10, max(numbers) <= 20)
try:
    random.uniform("a", 1)
except TypeError as error:
    print(type(error).__name__)
