# behaviour: shlex.join.quotes-only-what-needs-it
import shlex

for words in ([], ["ls", "-l"], ["echo", "two words", "it's", ""], ["a;b", "$HOME", "*.py", "x=1", "~", "a/b-c_d.e"], ["caf\u00e9", "new\nline", '"']):
    line = shlex.join(words)
    print(line, shlex.split(line) == words)
try:
    shlex.join(["a", 1])
except TypeError as error:
    print(error)
