# behaviour: builtins.str.format.errors-for-broken-fields
# Every short text of these characters is parsed like in CPython, or fails with the same error.
import itertools


def result(text):
    try:
        return repr(text.format(7, "ab"))
    except Exception as error:
        return f"{type(error).__name__}: {error}"


lines = [
    "{0:{1}", "{0!r", "{0!}", "{0!rx}", "{0!x}", "{0!é}", "{0", "{", "}", "{0[}", "{0[]}", "{1[0]x}", "{1[0]}", "{1[9]}", "{1[-1]}",
    "{0[a]}", "{0.}", "{0r}", "{0{1}}", "{9}", "{}{0}", "{0}{}", "{10000000000}", "{99999999999999999999}", "{1[99999999999999999999]}", "é{0:é>4}",
]
for text in lines:
    print(text, result(text))
for size in range(1, 6):
    count = 0
    for characters in itertools.product("{}[]:!0r", repeat=size):
        text = "".join(characters)
        if text[0] == "{":
            for character in text + " " + result(text):
                count = (count * 31 + ord(character)) % 1000003
    print(size, count)
