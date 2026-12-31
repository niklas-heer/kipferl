# behaviour: builtins.int.takes-no-new-attributes
# known-failure: a program can add attributes to a built-in class, where CPython raises TypeError
# known-signature: stdout line 1: expected "TypeError cannot set 'half' attribute of immutable type 'int'", got 'added 0.5'
# known-when: the program sets an attribute on a built-in class such as int
try:
    int.half = 0.5
    print("added", (8).half)
except TypeError as error:
    print(type(error).__name__, error)
