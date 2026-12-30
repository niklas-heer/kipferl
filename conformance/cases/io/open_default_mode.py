# behaviour: builtins.open.mode-defaults-to-reading-text
# file: in.txt "one\ntwo\n"
# known-failure: open() needs all three positional arguments
# known-signature: TypeError: expected 3 arguments, got 2
with open("in.txt") as handle:
    print(repr(handle.read()))
try:
    open("missing.txt")
except FileNotFoundError as error:
    print(type(error).__name__, error.args, str(error))
