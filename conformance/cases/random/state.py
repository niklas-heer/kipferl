# behaviour: random.getstate.keeps-the-place-of-the-generator
# behaviour: random.setstate.goes-back-to-a-place
import random

for source in (random, random.Random(3)):
    source.seed(3)
    source.gauss(0, 1)
    state = source.getstate()
    first = [source.random(), source.gauss(0, 1), source.randint(1, 100)]
    source.setstate(state)
    print([source.random(), source.gauss(0, 1), source.randint(1, 100)] == first)
    version, words, gauss_next = state
    print(version, len(words), words[:3], words[-1], gauss_next)

other = random.Random()
other.setstate(random.getstate())
print(other.random() == random.random())
for wrong in ((1, state[1], None), (3, (1, 2), None)):
    try:
        other.setstate(wrong)
    except ValueError as error:
        print(error)
