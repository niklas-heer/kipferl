# behaviour: syntax.AugAssign.names-the-operator-in-errors
total = 1
missing = None
try:
    total += missing
except TypeError as error:
    print(error)
try:
    total + missing
except TypeError as error:
    print(error)
try:
    total **= "2"
except TypeError as error:
    print(error)
print(type([].append).__name__, type(print).__name__, type(len).__name__, repr(print))
