# behaviour: syntax.Constant.unicode-escapes-in-text
# known-failure: the lexer knows only a few escape sequences
# known-signature: SyntaxError: invalid escape char
text = "gr\u00fc\u00dfe \U0001f600 \x41 \101 \N{BULLET}"
print(len(text), text.encode("utf-8"))
print(b"\x00\xff\101", r"\u00fc", "a\
b")
