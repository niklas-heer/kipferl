# behaviour: pprint.PrettyPrinter.stream-format-and-errors
# profiles: full
import io
from pprint import PrettyPrinter

stream = io.StringIO()
PrettyPrinter(stream=stream, width=20).pprint(["a" * 10, "b" * 10])
print(repr(stream.getvalue()))


class Hexadecimal(PrettyPrinter):
    def format(self, object, context, maxlevels, level):
        if isinstance(object, int):
            return hex(object), True, False
        return super().format(object, context, maxlevels, level)


print(Hexadecimal().pformat([10, {"a": 255}, (1, "x")]))
for options in ({"indent": -1}, {"depth": 0}, {"width": 0}):
    try:
        print(PrettyPrinter(**options))
    except ValueError as error:
        print(type(error).__name__, error.args)
