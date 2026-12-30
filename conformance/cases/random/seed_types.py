# behaviour: random.seed.accepts-text-bytes-and-large-numbers
# behaviour: random.Random.has-its-own-state
import random

for value in (0, -42, 2**40 + 7, True, "", "hello", "zoë", b"bytes", "long" * 100):
    random.seed(value)
    print(repr(value)[:12], random.random(), random.randrange(10**12))

random.seed("options")
print(random.randrange(5, 100, 7), random.randrange(100, 5, -7), random.randint(-5, 5), random.randint(0, 2**62))
print(random.sample(range(5000), 8), random.sample("abcdefgh", 3), random.sample((1, 2, 3), 3), random.choice(range(9)))
print(random.choices([1, 2, 3], k=4), random.choices("abc", weights=[1, 5, 2], k=4), random.choices("ab", cum_weights=[1, 9], k=4))
print([random.getrandbits(count) for count in (0, 1, 31, 32, 33, 61)])

own = random.Random(7)
random.seed(1)
print(own.random(), own.randint(1, 100), own.choice("xyz"), own.uniform(5, 6))
print(random.random())
