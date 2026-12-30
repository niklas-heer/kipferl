# behaviour: random.seed.repeats-every-function
# behaviour: random.randrange.rejects-floats
import random


def draw():
    numbers = list(range(1000))
    result = [random.random(), random.randrange(10**9), random.randint(0, 10**9), random.getrandbits(40)]
    result += [random.sample(numbers, 5), random.choice(numbers), random.choice("abcdefghij" * 20), random.uniform(1, 2)]
    random.shuffle(numbers)
    return result + [numbers[:5]]


random.seed(5)
first = draw()
second = draw()
random.seed(5)
print(draw() == first, draw() == second, first != second)
random.seed(6)
print(draw() != first)
random.seed(None)
unseeded = draw()
random.seed(None)
print(draw() != unseeded)
for arguments in ((1.5,), (1, 2.5), (1, 10, 1.5), ("a",)):
    try:
        print(random.randrange(*arguments))
    except TypeError as error:
        print(error)
print(sorted({random.randrange(0, 10, 5) for _ in range(200)}))
