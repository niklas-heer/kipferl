# behaviour: builtins.repr.control-characters
for code in range(32):
    print(repr(chr(code)))
print(repr("\x7f"), repr("\b"), ["\x08"])
