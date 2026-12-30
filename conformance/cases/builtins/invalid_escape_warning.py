# behaviour: runtime.stderr.warns-once-about-the-escapes-of-a-string
# volatile: cwd
# known-failure[built]: the source is compiled when the app is built, so the app does not repeat the warnings, and kipferl build does not show them
# known-signature[built]: stderr line 1: expected "<cwd>/case.py:5: SyntaxWarning: invalid escape sequence '\\['", got nothing
# known-about[built]: runtime.stderr
import re

print(re.findall("\[(\w+)\]\(", "[a](b) [c](d)"))
print("\d", "\s\s")
