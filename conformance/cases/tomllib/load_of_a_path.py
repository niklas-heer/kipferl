# behaviour: tomllib.load.takes-no-path
# profiles: full
# known-failure: tomllib.load() also takes a path, CPython only an open file
# known-signature: stdout line 1: expected "AttributeError 'str' object has no attribute 'read'", got "{'x': 1}"
# known-about: tomllib.load
# known-when: the program expects an error for a path
import tomllib

with open("a.toml", "w") as file:
    file.write("x = 1\n")
try:
    print(tomllib.load("a.toml"))
except AttributeError as error:
    print(type(error).__name__, error)
