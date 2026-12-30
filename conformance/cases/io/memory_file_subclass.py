# behaviour: io.StringIO.subclass-has-its-own-arguments
# behaviour: io.BytesIO.subclass-has-its-own-arguments
import io


class Named(io.StringIO):
    def __init__(self, name, *, tag=None):
        super().__init__("start\n")
        self.name = name
        self.tag = tag


class Packet(io.BytesIO):
    def __init__(self, kind, length):
        super().__init__(bytes([kind]) * length)
        self.kind = kind


class Loud(io.StringIO):
    def write(self, text):
        return super().write(text.upper())


named = Named("report", tag=3)
named.seek(0, 2)
print("more", file=named)
print(repr(named.getvalue()), named.name, named.tag, isinstance(named, io.TextIOBase))
packet = Packet(7, 3)
print(packet.read(2), packet.read(), packet.kind)
loud = Loud("init ")
print("hi", file=loud)
print(repr(loud.getvalue()))
again = io.StringIO("abc")
again.read(1)
again.__init__("new")
print(again.read(), io.StringIO(initial_value="k").read(), io.BytesIO(initial_bytes=b"k").read(), io.BytesIO(bytearray(b"ab")).read())
for call in (lambda: io.StringIO(5), lambda: io.BytesIO("a"), lambda: io.StringIO("a", "x"), lambda: io.StringIO("a", 5)):
    try:
        print(call())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
