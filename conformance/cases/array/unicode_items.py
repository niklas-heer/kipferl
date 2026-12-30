# behaviour: array.array.holds-characters
from array import array

print(array("u"), array("u", ""), array("u", "abc"), array("u", ["a", "b"]))
print(array("u", "it's"), array("u", "a\"'\n\\ü€😀\x00"))
text = array("u", "abc")
text.append("d")
text.extend("ef")
text.fromunicode("gh")
text[0] = "A"
print(text, len(text), text[0], text[1:3], "b" in text, text.pop(), text.tolist())
print(text.tounicode(), text + array("u", "!"), text == array("u", "Abcdefg"))
print(list(array("u", "aü😀").tobytes()))


def failure(action):
    try:
        action()
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)


failure(lambda: text.append("xy"))
failure(lambda: text.append(1))
failure(lambda: text.extend(array("i", [1])))
failure(lambda: array("i", "abc"))
failure(lambda: array("i", text))
failure(lambda: array("i").tounicode())
failure(lambda: array("i").fromunicode("a"))
failure(lambda: array("x"))
