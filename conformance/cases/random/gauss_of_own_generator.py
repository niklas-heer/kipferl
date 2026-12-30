# behaviour: random.Random.gauss.keeps-its-own-second-value
import random

first = random.Random("text")
second = random.Random(9)
print(first.gauss(0.0, 1.0), second.gauss(5, 1.0), first.gauss(1, 0.5), second.gauss(), first.gauss())
