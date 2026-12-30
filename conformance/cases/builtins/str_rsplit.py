# behaviour: builtins.str.rsplit.maxsplit-with-any-separator
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts + ["ä b  c€ d", " ä ", "a\u2003b\u3000c"]:
    for separator in [None, "€", " ", "b", "😀", "\u0301"]:
        for limit in [-1, 0, 1, 2]:
            parts = text.rsplit(separator, limit)
            print(len(parts), "|".join(parts))
print("aäbäc".rsplit("ä", maxsplit=1), "a ä b".rsplit(maxsplit=1))
try:
    "ä".rsplit("")
except ValueError as error:
    print(type(error).__name__, error.args)
