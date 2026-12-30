# behaviour: contextlib.redirect_stderr.captures-and-restores
# behaviour: contextlib.redirect_stdout.captures-and-restores
import io
import logging
import sys
import traceback
from contextlib import redirect_stderr, redirect_stdout

output, errors = sys.stdout, sys.stderr
buffer = io.StringIO()
redirect = redirect_stderr(buffer)
with redirect as target:
    print(target is buffer, sys.stderr is buffer, sys.stdout is output)
    with redirect:
        print("nested", file=sys.stderr)
    # The inner block must not end the outer one.
    sys.stderr.write("outer\n")
    logging.getLogger("app").warning("disk %d%% full", 91)
    traceback.print_exception(ValueError("shown"))
print(sys.stderr is errors, buffer.getvalue().splitlines())

both = io.StringIO()
try:
    with redirect_stdout(both), redirect_stderr(both):
        print("first")
        print("second", file=sys.stderr)
        raise KeyError("stop")
except KeyError as error:
    print("KeyError", error.args)
print(sys.stdout is output, sys.stderr is errors, both.getvalue().splitlines())

with redirect_stdout(sys.stderr):
    print("this goes to stderr")
with redirect_stdout(None):
    print("nobody sees this")
with redirect_stdout(io.StringIO()) as inner:
    print("inner")
print(repr(inner.getvalue()))
