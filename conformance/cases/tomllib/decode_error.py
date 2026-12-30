# behaviour: tomllib.loads.raises-tomldecodeerror
# profiles: full
import tomllib

for text in ("a =", "a = 1\na = 2", "[x", "a = 'b", " = 1", "a = 1979-13-01", "a = 01"):
    try:
        print(tomllib.loads(text))
    except tomllib.TOMLDecodeError as error:
        print(type(error).__name__, isinstance(error, ValueError), len(error.args))
