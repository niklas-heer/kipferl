# behaviour: builtins.str.center.width-in-characters
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts:
    for width in [-1, 0, 3, 5, 6, 7, 8, 11]:
        print(repr(text), width, [text.center(width), text.center(width, "*"), text.center(width, "€"), text.center(width, "😀")])
print([len("ä€😀".center(width)) for width in range(8)], repr("ä".center(True)))
for wrong in [("5",), (5, ""), (5, "ab"), (5, "e\u0301"), (5, 1), (5.0,), (), (5, "a", 1)]:
    try:
        "a".center(*wrong)
    except TypeError as error:
        print(len(wrong), error)
