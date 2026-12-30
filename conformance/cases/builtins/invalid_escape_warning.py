# behaviour: runtime.stderr.warns-once-about-the-escapes-of-a-string
# volatile: cwd
# known-failure[built]: the source is compiled when the app is built, so kipferl build shows the warnings and the app does not repeat them
# known-signature[built]: stderr line 1: expected "<cwd>/case.py:5: SyntaxWarning: invalid escape sequence '\\['", got nothing
# known-about[built]: runtime.stderr
import re

print(re.findall("\[(\w+)\]\(", "[a](b) [c](d)"))
print("\d", "\s\s")
