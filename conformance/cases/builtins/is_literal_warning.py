# behaviour: runtime.stderr.warns-about-is-with-a-literal
# volatile: cwd
# known-failure: the compiler does not warn about 'is' with a literal
# known-signature: stderr line 1: expected '<cwd>/case.py:4: SyntaxWarning: "is" with \'str\' literal. Did you mean "=="?', got nothing
# known-about: runtime.stderr
x = 5
print(x is "a", x is not "b")
