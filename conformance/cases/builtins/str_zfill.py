# behaviour: builtins.str.zfill.width-in-characters
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
for text in texts + ["-ä1", "+€", "-5", "42"]:
    print(repr(text), [text.zfill(width) for width in [-1, 0, 2, 5, 8]])
for wrong in ["5", 5.0, None]:
    try:
        "a".zfill(wrong)
    except TypeError as error:
        print(error)
