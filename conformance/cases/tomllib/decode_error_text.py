# behaviour: tomllib.loads.names-the-problem-and-the-place
# profiles: full
# volatile: traceback
# known-failure: the text of the error differs, it shows the line of the document
# known-signature: tomllib.TOMLDecodeError: invalid TOML: TOML parse error at line 2, column 4
# known-when: the program shows or compares the text of the error
import tomllib

print(tomllib.loads("a = 1"))
tomllib.loads("a = 1\nb == 2\n")
