# behaviour: contextlib.suppress.hides-only-the-given-errors
# behaviour: contextlib.nullcontext.gives-its-value
# behaviour: contextlib.closing.closes-after-an-error
# behaviour: contextlib.chdir.returns-to-the-old-folder
# behaviour: contextlib.AbstractContextManager.is-a-base-with-an-enter-method
import os
from contextlib import AbstractContextManager, chdir, closing, nullcontext, suppress


class Door:
    def close(self):
        print("closed")


class Quiet(AbstractContextManager):
    def __exit__(self, kind, error, trace):
        print("hides", kind.__name__)
        return True


def run(manager, error=None):
    try:
        with manager as value:
            if error is not None:
                raise error
        return "done", type(value).__name__
    except Exception as raised:
        return type(raised).__name__, raised.args


print(run(suppress(OSError, KeyError), FileNotFoundError("a")), run(suppress(OSError), KeyError("b")), run(suppress(), KeyError("c")))
print(run(nullcontext()), run(nullcontext(4)), run(nullcontext(enter_result="x"), ValueError("d")))
print(run(closing(Door())), run(closing(Door()), ValueError("e")))
print(run(Quiet(), ValueError("f")))
try:
    AbstractContextManager()
except TypeError as error:
    print(type(error).__name__, error.args)
print(isinstance(Quiet(), AbstractContextManager), isinstance(Door(), AbstractContextManager))

start = os.getcwd()
root = chdir("/")
with root as value:
    print(value, os.getcwd())
    with chdir("/usr"), root:
        print(os.getcwd())
    print(os.getcwd())
print(os.getcwd() == start, run(root, ValueError("g")), os.getcwd() == start)
print(run(chdir("/no/such/folder")), os.getcwd() == start)
