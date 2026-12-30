# behaviour: collections.UserDict.is-easy-to-extend
from collections import UserDict, UserList, UserString


class Lower(UserDict):
    def __setitem__(self, key, value):
        super().__setitem__(key.lower(), value)


headers = Lower({"Content-Type": "text"}, HOST="x")
headers["Accept"] = "*"
print(headers, headers.data, len(headers), "host" in headers, headers.get("nope"), sorted(headers.keys()))
print(headers.pop("host"), headers == {"content-type": "text", "accept": "*"}, headers.setdefault("a", 1))
items = UserList([3, 1])
items.append(2)
items.sort()
print(items, items[0], items + [9], items == [1, 2, 3], len(items), items[1:], items.index(2))
text = UserString("Hello")
print(text, repr(text), text.upper(), text + "!", len(text), text == "Hello", text[1:3], "ell" in text)
