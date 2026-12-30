# behaviour: builtins.str.startswith.limits-and-tuples
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
parts = ['"', "b", "€", "😀", "\u0301", "e\u0301", "", "zz"]
ranges = [(), (1,), (3,), (-2,), (99,), (-99,), (0, 2), (1, -1), (-3, 99), (3, 1), (None, 3), (2, None), (True, 4)]
for text in texts:
    for part in parts:
        print(repr(text), repr(part), [text.startswith(part, *limits) for limits in ranges])
    print([text.startswith(("€", '"', "x", "😀"), *limits) for limits in ranges], text.startswith(()))
for wrong in [(1,), (["a"],), (("b", 1),), ("a", "b"), ("a", 1.0), (), ("a", 1, 2, 3)]:
    try:
        "abc".startswith(*wrong)
    except TypeError as error:
        print(wrong, error)
