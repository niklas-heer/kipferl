# behaviour: builtins.repr.escapes-characters-that-cannot-be-printed
for text in ("\x7f\x80\x9f", "\xa0\xad", "\u200b\u2028", "\ue000\ufeff", "\U000e0001", "a\u00e9\u20ac"):
    print(repr(text), [text])
