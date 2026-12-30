# behaviour: builtins.str.methods-accept-lone-surrogates
# known-failure: repr writes a lone surrogate itself instead of its escape
# known-signature: stdout line 3: expected "'a \\udc80 b'", got "'a \\x80 b'"
text = str("a \udc80 b")
print([ascii(part) for part in text.split()])
print(ascii(text.replace("a", "c")), ascii(text.casefold()), len(text.rsplit(" ", 1)))
print(repr(text))
