# behaviour: tomllib.loads.names-the-problem-and-the-place
# profiles: full
# known-failure: the text of the error differs, it shows the line of the document
# known-signature: stdout line 1: expected 'Invalid value (at line 2, column 4)', got 'invalid TOML: TOML parse error at line 2, column 4'
import tomllib

try:
    tomllib.loads("a = 1\nb == 2\n")
except tomllib.TOMLDecodeError as error:
    print(error)
