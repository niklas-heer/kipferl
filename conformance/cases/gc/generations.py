# behaviour: gc.collect.checks-the-generation
import gc

for generation in (0, 1, 2, True):
    print(gc.collect(generation) >= 0, gc.collect(generation=generation) >= 0)
for generation in (3, -1, "a", 1.5):
    try:
        print(gc.collect(generation))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
try:
    print(gc.collect(generation=5))
except ValueError as error:
    print(error)
