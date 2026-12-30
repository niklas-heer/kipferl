# behaviour: builtins.float.ignores-space-around-a-number
# known-failure: float() raises ValueError for a number with space or a line end after it, so remove that space first
# known-signature: ValueError: could not convert string to float: '1 '
print([float(text) for text in (" 1", "1 ", "2.5\n", "\t-3e2 \r\n", " inf ")])
