# behaviour: builtins.str.split.maxsplit-with-any-separator
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts + ["ä b  c€ d", " ä ", "a\u2003b\u3000c"]:
    for separator in [None, "€", " ", "b", "😀", "\u0301"]:
        for limit in [-1, 0, 1, 2]:
            parts = text.split(separator, limit)
            print(len(parts), "|".join(parts))
print("aäbäc".split("ä", maxsplit=1), "a ä b".split(maxsplit=1))
try:
    "ä".split("")
except ValueError as error:
    print(type(error).__name__, error.args)
