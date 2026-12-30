# behaviour: builtins.open.mode-defaults-to-reading-text
# file: in.txt "one\ntwo\n"
with open("in.txt") as handle:
    print(repr(handle.read()))
try:
    open("missing.txt")
except FileNotFoundError as error:
    print(type(error).__name__, error.args, str(error))
