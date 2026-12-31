# behaviour: tomllib.TOMLDecodeError.is-a-value-error
# profiles: full
import tomllib

for text in ("a = ", "a = 1\na = 2", "[a", "a = 'x", "= 1", "a = 01"):
    try:
        tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        print(repr(text), type(error).__name__, type(error).__mro__[1].__name__)
