# behaviour: runtime.stderr.warns-once-about-the-escapes-of-a-string
# volatile: cwd
# known-failure: every wrong escape in a string gives a warning, CPython warns once per string
# known-signature: stderr line 1: expected "<cwd>/case.py:5: SyntaxWarning: invalid escape sequence '\\['", got "case.py:5: SyntaxWarning: invalid escape sequence '\\['"
# known-failure[run]: every wrong escape in a string gives a warning, CPython warns once per string
# known-signature[run]: stderr line 3: expected "<cwd>/case.py:6: SyntaxWarning: invalid escape sequence '\\d'", got "<cwd>/case.py:5: SyntaxWarning: invalid escape sequence '\\w'"
import re

print(re.findall("\[(\w+)\]\(", "[a](b) [c](d)"))
print("\d", "\s\s")
