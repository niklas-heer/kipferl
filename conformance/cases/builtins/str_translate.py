# behaviour: builtins.str.translate.replaces-each-character
# behaviour: builtins.str.maketrans.builds-a-table
from collections import defaultdict


class Shift:
    def __getitem__(self, code):
        if code == 97:
            raise KeyError(code)
        return code + 1


class Missing(dict):
    def __missing__(self, code):
        return "?"


text = "abc \xe4\u20ac\U0001f600"
print(ascii(text.translate({97: "x", 98: None, 99: 0x20AC, 228: "ae", 0x1F600: ":)", 32: ""})))
print(ascii(text.translate({})), ascii(text.translate(Shift())), text.translate(Missing({97: 65})), text.translate(defaultdict(lambda: "-")))
print("hello".translate(str.maketrans("el", "ip", "o")), "a.b,c".translate(str.maketrans("", "", ".,")), "abc".translate(["q"] * 98 + ["r"]))
print(str.maketrans({"a": "b", 98: None, "c": 5}), str.maketrans("ab", "cd", "bz"), str.maketrans("aa", "bc"), str.maketrans("", ""))
for call in (
    lambda: text.translate(5), lambda: text.translate(None), lambda: text.translate({97: 1.5}), lambda: text.translate({97: 0x110000}),
    lambda: text.translate({97: b"x"}), lambda: text.translate(), lambda: str.maketrans("abc"), lambda: str.maketrans({"ab": 1}),
    lambda: str.maketrans({1.5: 1}), lambda: str.maketrans("ab", "c"), lambda: str.maketrans(1, "a"), lambda: str.maketrans("a", 1),
    lambda: str.maketrans("a", "b", 1), lambda: str.maketrans(), lambda: str.maketrans({"a": 1}, "b"),
):
    try:
        print(call())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
