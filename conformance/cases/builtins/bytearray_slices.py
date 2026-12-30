# behaviour: builtins.bytearray.slices-with-steps
import sys

data = bytearray(b"abcdef")
bounds = [None, 0, 2, -1, -99, 99, sys.maxsize]
for start in bounds:
    for stop in bounds:
        print([bytes(data[start:stop:step]) for step in [None, 1, 2, -1, -2]])
print(data[True], data[-1], data[1:3] == b"bc")
