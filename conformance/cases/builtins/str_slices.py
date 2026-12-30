# behaviour: builtins.str.slices-count-characters
texts = ['aüb"c"', "ä€b€", "x😀y😀", "ae\u0301b e\u0301", "plain text", ""]
bounds = [None, 0, 1, 3, -1, -2, 99, -99]
for text in texts:
    for start in bounds:
        for stop in bounds:
            print([text[start:stop:step] for step in [None, 1, 2, -1, -2]])
    for index in range(-7, 7):
        try:
            print(text[index], end=" ")
        except IndexError as error:
            print(error, end=" ")
    print(len(text), list(text), str(text)[::-1], text[True:])
