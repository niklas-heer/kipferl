# behaviour: random.Random.uniform.uses-the-random-of-a-subclass
# behaviour: random.Random.gauss.uses-the-random-of-a-subclass
# behaviour: random.Random.choices.uses-the-random-of-a-subclass
# behaviour: random.Random.randrange.uses-the-bits-of-a-subclass
# behaviour: random.Random.shuffle.uses-the-bits-of-a-subclass
# A subclass that replaces random() or getrandbits() decides about all other methods.
import random


class Fixed(random.Random):
    calls = 0

    def random(self):
        self.calls += 1
        return 0.3


class Bits(random.Random):
    calls = 0

    def getrandbits(self, k):
        self.calls += 1
        return self.calls % 2


class Both(Fixed):
    def getrandbits(self, k):
        self.calls += 100
        return 1


class Range(random.Random):
    def randrange(self, start, stop=None, step=1):
        return start, stop, step


def show(name, make, method):
    generator = make(5)
    print(name, make.__name__, method(generator), generator.calls)


def shuffled(generator):
    items = [1, 2, 3, 4]
    generator.shuffle(items)
    return items


for make in [Fixed, Bits, Both]:
    show("uniform", make, lambda generator: generator.uniform(1, 3))
    show("gauss", make, lambda generator: [generator.gauss(0, 1), generator.gauss(0, 1)])
    show("randint", make, lambda generator: generator.randint(1, 6))
    show("randrange", make, lambda generator: generator.randrange(2, 20, 3))
    show("randrange", make, lambda generator: generator.randrange(9))
    show("choice", make, lambda generator: generator.choice("abcdef"))
    show("choices", make, lambda generator: generator.choices("abcdef", k=3))
    show("weights", make, lambda generator: generator.choices("abc", [1, 2, 3], k=3))
    show("shuffle", make, shuffled)
for make in [Bits]:
    show("sample", make, lambda generator: generator.sample([1, 2], 1))
print(Range(1).randint(3, 8))

# The attribute of one object counts too.
generator = random.Random(3)
generator.random = lambda: 0.5
print(generator.uniform(0, 1), generator.choices("ab", k=2))
