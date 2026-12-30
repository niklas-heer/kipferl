# behaviour: builtins.repr.escapes-characters-that-cannot-be-printed
# known-failure: repr() shows characters above U+007E that cannot be printed as they are
# known-signature: stdout line 1: expected "'\\x7f\\x80\\x9f' ['\\x7f\\x80\\x9f']", got "'\\x7f\x80\x9f' ['\\x7f\x80\x9f']"
for text in ("\x7f\x80\x9f", "\xa0\xad", "\u200b\u2028", "\ue000\ufeff", "\U000e0001", "a\u00e9\u20ac"):
    print(repr(text), [text])
