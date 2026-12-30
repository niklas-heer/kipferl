# behaviour: shlex.split.follows-shell-quoting-rules
import shlex

for text in (
    "ls -l 'my file' \"a b\"",
    r"echo a\ b 'it'\''s' \"x\"",
    "a  b\tc\nd",
    "x=1 '' \"\"",
    'say "a \\"quoted\\" word" # not a comment',
    "ünï cödé",
):
    print(shlex.split(text))
print(shlex.split("a b # comment", comments=True), shlex.split("a\\ b", posix=False), shlex.split("'a b'", posix=False))
for word in ("plain", "two words", "it's", "", "a/b-c_d.e", "$HOME", "semi;colon", "ü"):
    print(shlex.quote(word), end=" ")
print()
command = ["git", "commit", "-m", "it's done", "a b"]
print(shlex.join(command), shlex.split(shlex.join(command)) == command)
for text in ("unclosed 'quote", "ends with \\"):
    try:
        shlex.split(text)
    except ValueError as error:
        print(error)
