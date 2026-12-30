# behaviour: traceback.format_exc.takes-limit-and-chain
# behaviour: traceback.print_exc.takes-limit-and-chain
# behaviour: traceback.format_exception.takes-limit-and-chain
import io
import sys
import traceback


def inner():
    raise KeyError("first")


def outer():
    try:
        inner()
    except KeyError as error:
        print("caught", error)
        raise ValueError("second") from error


def show(label, text):
    text = "".join(text)
    places = [text.count(f", in {name}\n") for name in ("inner", "outer", "<module>")]
    print(label, places, text.count("direct cause"), text.count("KeyError"), text.splitlines()[-1])


try:
    outer()
except ValueError as error:
    print("caught", error)
    show("all", traceback.format_exc())
    for limit in 0, 1, -1, 5:
        show(limit, traceback.format_exc(limit=limit))
    show("one place", traceback.format_exc(1))
    show("two places", traceback.format_exc(1, False))
    show("no chain", traceback.format_exc(chain=False))

    streams = [io.StringIO() for _ in range(6)]
    traceback.print_exc(limit=1, file=streams[0])
    traceback.print_exc(chain=False, file=streams[1])
    traceback.print_exc(1, streams[2])
    traceback.print_exc(None, streams[3], False)
    traceback.print_exc(-1, file=streams[4])
    sys.stderr = streams[5]
    traceback.print_exc(limit=1)
    traceback.print_exc(1)
    sys.stderr = sys.__stderr__
    for stream in streams:
        show("printed", stream.getvalue())

    kind, frames = type(error), error.__traceback__
    show("format limit", traceback.format_exception(error, limit=1))
    show("format no chain", traceback.format_exception(error, chain=False))
    show("format three", traceback.format_exception(kind, error, frames))
    show("format four", traceback.format_exception(kind, error, frames, -1))
    show("format five", traceback.format_exception(kind, error, frames, 1, False))
    show("format names", traceback.format_exception(kind, value=error, tb=None))
