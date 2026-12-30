# behaviour: builtins.slice.bounds-beyond-32-bits
import sys

for values in ["aä€", b"abc", [1, 2, 3], (1, 2, 3)]:
    for bound in [sys.maxsize, -sys.maxsize, 2**32, -(2**32), 2**32 + 1, 2**31 - 1, -(2**31)]:
        print(values[bound:], values[:bound], values[::bound], values[-1::bound], values[1:][:bound])
        try:
            print(values[bound])
        except IndexError as error:
            print(type(error).__name__, error.args)
print(slice(1, 2).start)
