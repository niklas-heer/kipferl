# behaviour: reprlib.repr.shortens-a-frozenset
import reprlib

for size in (0, 1, 6, 7, 100):
    print(reprlib.repr(frozenset(range(size))))
