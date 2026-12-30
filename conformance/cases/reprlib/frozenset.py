# behaviour: reprlib.repr.shortens-a-frozenset
# known-failure: the engine has no frozenset type
# known-signature: NameError: name 'frozenset' is not defined
import reprlib

for size in (0, 1, 6, 7, 100):
    print(reprlib.repr(frozenset(range(size))))
