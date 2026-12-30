# behaviour: syntax.Constant.raw-string-keeps-an-escaped-quote
# known-failure: a backslash before a quote ends a raw string too early
# known-signature: SyntaxError: expected newline after line continuation character
print(r"(['\"])x", len(r'\''), repr(r"\"\\"))
