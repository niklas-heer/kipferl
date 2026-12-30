# behaviour: random.Random.works-without-init
# A Random without __init__ is not seeded. It gives zeros until somebody seeds it.
import pickle
import random


class Quiet(random.Random):
    def __init__(self, name):
        self.name = name
        self._generator = "my own"


first = Quiet("first")
second = Quiet("second")
print(first.name, first._generator, first.random(), second.getrandbits(8))
first.seed(7)
second.seed(7)
print(first.random() == second.random(), first.random())

loaded = pickle.loads(b"\x80\x02crandom\nRandom\n)\x81.")
print(loaded.random())
loaded.seed(3)
print(loaded.random(), loaded.gauss_next)
