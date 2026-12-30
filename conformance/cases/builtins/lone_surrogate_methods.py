# behaviour: builtins.str.methods-accept-lone-surrogates
text = str("a \udc80 b")
print([ascii(part) for part in text.split()])
print(ascii(text.replace("a", "c")), ascii(text.casefold()), len(text.rsplit(" ", 1)))
print(repr(text))
