# behaviour: runtime.stderr.warns-about-an-assertion-on-a-tuple
# volatile: cwd
# known-failure: the compiler does not warn about an assertion on a tuple, which is always true
# known-signature: stderr line 1: expected '<cwd>/case.py:3: SyntaxWarning: assertion is always true, perhaps remove parentheses?', got nothing
# known-about: runtime.stderr
assert (1, "x")
print("the assertion is always true")
