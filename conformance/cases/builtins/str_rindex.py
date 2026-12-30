# behaviour: builtins.str.rindex.last-position-or-error
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
parts = ['"', "b", "€", "😀", "\u0301", "e\u0301", "", "zz"]
ranges = [(), (1,), (-2,), (99,), (0, 2), (1, -1), (None, 3), (2, None)]
for text in texts:
    for part in parts:
        for limits in ranges:
            try:
                print(repr(text), repr(part), limits, text.rindex(part, *limits))
            except ValueError as error:
                print(type(error).__name__, error.args)
for wrong in [(1,), ("a", "b"), ("a", 1.0), (), ("a", 1, 2, 3)]:
    try:
        "abc".rindex(*wrong)
    except TypeError as error:
        print(wrong, error)
