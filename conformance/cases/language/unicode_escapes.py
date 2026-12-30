# behaviour: syntax.Constant.unicode-escapes-in-text
# known-failure: \N{NAME} escapes are not supported
# known-signature: SyntaxError: \N{...} escapes are not supported by Kipferl yet; use \u or \U instead
text = "gr\u00fc\u00dfe \U0001f600 \x41 \101 \N{BULLET}"
print(len(text), text.encode("utf-8"))
print(b"\x00\xff\101", r"\u00fc", "a\
b")
