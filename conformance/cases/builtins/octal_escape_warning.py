# behaviour: runtime.stderr.warns-about-an-octal-escape-above-377
# volatile: cwd
# known-failure: an octal escape above \377 gets the warning for an unknown escape
# known-signature: stderr line 1: expected "<cwd>/case.py:3: SyntaxWarning: invalid octal escape sequence '\\777'", got "<cwd>/case.py:3: SyntaxWarning: invalid escape sequence '\\777'"
# known-about: runtime.stderr
# known-failure[built]: the source is compiled when the app is built, so kipferl build shows the warnings and the app does not repeat them
# known-signature[built]: stderr line 1: expected "<cwd>/case.py:3: SyntaxWarning: invalid octal escape sequence '\\777'", got nothing
# known-about[built]: runtime.stderr
print(["\377", "\777"])
