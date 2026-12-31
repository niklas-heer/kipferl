# behaviour: traceback.format_exc.shows-causes-and-contexts
# behaviour: traceback.print_exc.shows-causes-and-contexts
# behaviour: builtins.BaseException.__context__.is-the-handled-exception
# behaviour: builtins.BaseException.__cause__.sets-suppress-context
# volatile: cwd
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 2: expected '  File "<cwd>/case.py", line 16, in convert', got '  File "case.py", line 16, in convert'
# known-about[built]: traceback.format_exception
# known-when[built]: something needs the full path of the source file
import sys
import traceback


def read():
    raise KeyError("port")


def convert():
    try:
        read()
    except KeyError as error:
        print("caught", type(error).__name__, error.args)
        raise ValueError("no port") from error


def start():
    try:
        convert()
    except ValueError as error:
        print("caught", type(error).__name__, error.args)
        raise RuntimeError("cannot start")


def hidden():
    try:
        read()
    except KeyError as error:
        print("caught", type(error).__name__, error.args)
        raise ValueError("hidden") from None


def unraised():
    raise ValueError("unraised") from KeyError("never raised")


def in_finally():
    try:
        read()
    finally:
        raise OSError("closing")


def in_callee():
    try:
        read()
    except KeyError as error:
        print("caught", type(error).__name__, error.args)
        hidden()


def again():
    try:
        read()
    except KeyError as error:
        print("caught", type(error).__name__, error.args)
        raise error


def bare():
    try:
        read()
    except KeyError as error:
        print("caught", type(error).__name__, error.args)
        raise


def from_generator():
    def numbers():
        yield 1
        raise StopIteration("early")

    stream = numbers()
    next(stream)
    next(stream)


def circle():
    first = ValueError("first")
    try:
        try:
            raise first
        except ValueError as error:
            print("caught", type(error).__name__, error.args)
            raise KeyError("second")
    except KeyError as second:
        print(second.__context__ is first, first.__context__)
        raise first


def given_circle():
    first, second = ValueError("a"), ValueError("b")
    first.__context__ = second
    second.__context__ = first
    try:
        raise first
    except ValueError as error:
        print("caught", type(error).__name__, error.args)
        raise KeyError("end")


class Broken(Exception):
    def __str__(self):
        raise ValueError("no text")


def unprintable():
    try:
        raise Broken
    except Broken as error:
        print("caught", type(error).__name__, error.args)
        raise ValueError("one\ntwo") from error


for run in (start, hidden, unraised, in_finally, in_callee, again, bare, from_generator, circle, given_circle, unprintable):
    print("==", run.__name__)
    try:
        run()
    except Exception as error:
        print(repr(error.__cause__), repr(error.__context__), error.__suppress_context__)
        print(traceback.format_exc(), file=sys.stderr)
        print(traceback.format_exc() == "".join(traceback.format_exception(error)))
try:
    start()
except RuntimeError as error:
    print("caught", type(error).__name__, error.args)
    traceback.print_exc(chain=False)
    traceback.print_exc()

error = ValueError("x")
error.__cause__ = None
print(error.__cause__, error.__suppress_context__)
for name in ("__cause__", "__context__", "__suppress_context__", "__traceback__"):
    try:
        setattr(error, name, 5)
    except TypeError as problem:
        print(name, problem)
