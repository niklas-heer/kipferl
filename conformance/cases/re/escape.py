# behaviour: re.escape.quotes-special-characters
import re

text = "a.b*c?[x] {1} (y) ^$|\\+-_'\"#&~\t\n!/:;<=>@%é"
print(re.escape(text))
print(re.escape(b"a.b\xff"), repr(re.escape("")))
print(re.fullmatch(re.escape(text), text) is not None)
