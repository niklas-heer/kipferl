# behaviour: builtins.str.methods-accept-lone-surrogates
# known-failure: split, rsplit, replace and casefold raise TypeError for text with a lone surrogate, and repr writes the surrogate itself
# known-signature: TypeError: expected string
text = str("a \udc80 b")
print([ascii(part) for part in text.split()])
print(ascii(text.replace("a", "c")), ascii(text.casefold()), len(text.rsplit(" ", 1)))
print(repr(text))
