# behaviour: syntax.Yield.runs-the-blocks-of-a-suspended-generator-at-the-end
import atexit
import sys

NAME = "exit"


class Resource:
    def __enter__(self):
        return self

    def __exit__(self, kind, value, traceback):
        print("close", kind.__name__, NAME, flush=True)


def managed():
    with Resource():
        try:
            yield 1
        finally:
            print("finally", len(NAME), flush=True)


generator = managed()
print(next(generator))
atexit.register(print, "atexit first", flush=True)
sys.exit(3)
