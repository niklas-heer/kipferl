# behaviour: builtins.BaseException.__traceback__.names-lines-and-functions
# behaviour: builtins.BaseException.with_traceback.replaces-the-traceback
# behaviour: sys.exc_info.has-the-traceback
# behaviour: traceback.format_tb.formats-a-traceback-object
# volatile: cwd
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stdout line 5: expected 'True True', got 'True False'
# known-about[built]: builtins.BaseException.__traceback__
# known-when[built]: something needs the full path of the source file
import os
import sys
import traceback


def inner(value):
    raise ValueError(value)


def outer(value):
    inner(value)


def places(tb):
    found = []
    while tb is not None:
        code = tb.tb_frame.f_code
        found.append((tb.tb_lineno, code.co_name, os.path.basename(code.co_filename)))
        tb = tb.tb_next
    return found


class Manager:
    def __enter__(self):
        return self

    def __exit__(self, kind, error, tb):
        print(kind.__name__, places(tb), tb is error.__traceback__)
        return True


with Manager():
    outer("in with")

fresh = KeyError("never raised")
print(fresh.__traceback__, fresh.with_traceback(None) is fresh)
try:
    outer(1)
except ValueError as error:
    print("caught", type(error).__name__, error.args)
    kept = error.__traceback__
    print(places(kept), type(kept), type(kept.tb_frame), type(kept.tb_frame.f_code))
    print(sys.exc_info()[2] is kept, kept.tb_frame.f_code.co_filename == __file__)
    print("".join(traceback.format_tb(kept)), file=sys.stderr)
    print(traceback.format_tb(kept, 1), traceback.format_tb(kept, -1), traceback.format_tb(None), file=sys.stderr)
    print(places(error.with_traceback(None).__traceback__), places(kept))
    print(places(fresh.with_traceback(kept.tb_next).__traceback__))
try:
    raise fresh
except KeyError as error:
    print(places(error.__traceback__), len(places(kept)))
    print(traceback.format_exception(error), file=sys.stderr)
    print(traceback.format_exception(KeyError, error, None), file=sys.stderr)
print(sys.exc_info())


def countdown(number):
    if number == 0:
        raise ValueError("deep")
    countdown(number - 1)


def ping(number):
    if number == 0:
        raise ValueError("deep")
    pong(number - 1)


def pong(number):
    ping(number)


for depth in (0, 2, 3, 4, 5, 50):
    try:
        countdown(depth)
    except ValueError as error:
        print(depth, len(places(error.__traceback__)))
        print(traceback.format_exc(), file=sys.stderr)
        print(traceback.format_exc(limit=2), traceback.format_exc(limit=-4), file=sys.stderr)
try:
    ping(12)
except ValueError as error:
    print("caught", type(error).__name__, error.args)
    print(traceback.format_exc(), file=sys.stderr)
