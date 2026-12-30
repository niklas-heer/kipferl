# behaviour: traceback.format_exc.finds-the-exception-that-is-handled
# behaviour: traceback.print_exc.writes-to-the-given-file
# behaviour: traceback.format_exception.takes-an-exception-or-three-values
# behaviour: sys.exc_info.gives-the-exception-that-is-handled
import io
import sys
import traceback


def last_line():
    return traceback.format_exc().splitlines()[-1]


def printed():
    output = io.StringIO()
    traceback.print_exc(file=output)
    return output.getvalue()


print(repr(traceback.format_exc()), sys.exc_info())
try:
    raise KeyError("outer")
except KeyError as outer:
    print(last_line(), printed() == traceback.format_exc(), printed().splitlines()[0], sys.exc_info()[1] is outer)
    try:
        raise ValueError("inner")
    except ValueError as inner:
        print(last_line(), sys.exc_info()[:2] == (ValueError, inner))
    try:
        print(last_line())
    finally:
        print(last_line())
    kind, value, trace = sys.exc_info()
    print(kind, repr(value))
    lines = "".join(traceback.format_exception(kind, value, trace)).splitlines()
    print(lines[0], lines[-1], "".join(traceback.format_exception(outer)).splitlines() == lines)
print(sys.exc_info(), repr(traceback.format_exc()))
