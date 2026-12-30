# behaviour: builtins.str.rpartition.non-ascii-text
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts:
    for separator in ['"', "b", "€", "😀", "\u0301", "e\u0301", "zz"]:
        parts = text.rpartition(separator)
        print(parts, "".join(parts) == text)
try:
    "ä".rpartition("")
except ValueError as error:
    print(type(error).__name__, error.args)
