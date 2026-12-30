# behaviour: contextlib.ExitStack.leaves-in-reverse-order
from contextlib import ExitStack, contextmanager


@contextmanager
def tag(name):
    print("enter", name)
    try:
        yield name
    finally:
        print("leave", name)


def failing(error):
    def leave(*details):
        raise error
    return leave


def run(*callbacks, error=None):
    try:
        with ExitStack() as stack:
            for callback in callbacks:
                stack.push(callback)
            if error is not None:
                raise error
        print("done")
    except Exception as raised:
        chain = []
        while raised is not None:
            chain.append(repr(raised))
            raised = raised.__context__
        print(chain)


with ExitStack() as stack:
    print([stack.enter_context(tag(name)) for name in "ab"])
    stack.push(lambda *details: print("pushed", details))
    stack.callback(print, "callback", 1, sep="-")

hide = lambda kind, error, trace: kind is not None
run(hide, error=OSError("hidden"))
run(hide, failing(ValueError("in a callback")))
run(failing(ValueError("first")), failing(KeyError("second")), error=OSError("body"))

first = ExitStack()
first.callback(print, "kept")
second = first.pop_all()
first.close()
print("moved")
second.close()
second.close()
try:
    ExitStack().enter_context(3)
except TypeError as error:
    print(type(error).__name__, error.args)
