# behaviour: builtins.str.expandtabs.columns-in-characters
for text in ["ä\tb", "€€\tb\tc", "😀\t😀\n\tä\r\tx", "e\u0301\tx", "\t", "none", ""]:
    print(repr(text), [text.expandtabs(), text.expandtabs(4), text.expandtabs(1), text.expandtabs(0), text.expandtabs(-1)])
