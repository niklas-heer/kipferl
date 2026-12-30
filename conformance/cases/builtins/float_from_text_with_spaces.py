# behaviour: builtins.float.ignores-space-around-a-number
print([float(text) for text in (" 1", "1 ", "2.5\n", "\t-3e2 \r\n", " inf ")])
