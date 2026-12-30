# behaviour: builtins.TextFile.__iter__.yields-lines-with-endings
# file: in.txt "one\n\ntwo\r\nthree"
# known-failure: open() takes no keyword arguments
# known-signature: TypeError: nativefunc does not accept keyword arguments
with open("in.txt", "r", encoding="utf-8") as handle:
    print([line for line in handle])
    print(list(handle))
with open("in.txt", "r", encoding="utf-8") as handle:
    print(repr(next(handle)), repr(handle.read()))
