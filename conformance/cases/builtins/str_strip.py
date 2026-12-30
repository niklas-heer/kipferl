# behaviour: builtins.str.strip.any-white-space-and-none
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts:
    for characters in [None, "a", "€", "b€", "\u0301", "😀x", ""]:
        print([text.strip(characters), text.lstrip(characters), text.rstrip(characters)])
spaces = "\t\n\v\f\r\x1c\x1d\x1e\x1f \x85\xa0\u1680\u2000\u200a\u2028\u2029\u202f\u205f\u3000"
print([(spaces + "ä b" + spaces).strip(), len((spaces + "ä" + spaces).lstrip()), len((spaces + "ä" + spaces).rstrip(None)), spaces.strip()])
print([ord(c) for c in "\u200bä\ufeff".strip()])
try:
    "a".strip(1)
except TypeError as error:
    print(error)
