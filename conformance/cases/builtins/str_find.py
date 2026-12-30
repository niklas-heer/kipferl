# behaviour: builtins.str.find.position-in-characters
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
parts = ['"', "b", "€", "😀", "\u0301", "e\u0301", "", "zz"]
ranges = [(), (1,), (3,), (-2,), (99,), (-99,), (0, 2), (1, -1), (-3, 99), (3, 1), (None, 3), (2, None), (True, 4)]
for text in texts:
    for part in parts:
        print(repr(text), repr(part), [text.find(part, *limits) for limits in ranges])
quoted = 'aüb"c"'
start = quoted.find('"')
print(start, quoted[start:], quoted[start + 1 : quoted.find('"', start + 1)])
for wrong in [(1,), ("a", "b"), ("a", 1.0), (), ("a", 1, 2, 3)]:
    try:
        "abc".find(*wrong)
    except TypeError as error:
        print(wrong, error)
