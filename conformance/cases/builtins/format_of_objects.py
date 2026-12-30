# behaviour: builtins.format.refuses-a-format-for-objects-without-one
# behaviour: builtins.str.format.refuses-a-format-for-objects-without-one
class Plain:
    def __str__(self):
        return "plain"


class Own:
    def __format__(self, spec):
        return f"<{spec}>"


for value in (None, [1], (1,), {1: 2}, {3}, b"a", bytearray(b"b"), Plain(), Plain, range(3), ValueError("x")):
    print(format(value), format(value, "") == f"{value}" == "{}".format(value))
    for spec in (">8", "d", ".2f"):
        for call in (lambda: format(value, spec), lambda: f"{value:{spec}}", lambda: ("{:" + spec + "}").format(value)):
            try:
                print(call())
            except TypeError as error:
                print(error)
print(f"{Own():>8}", f"{None!s:>8}", f"{[1]!r:<6}|", f"{True:>4}", f"{True:d}", f"{2:.1f}", f"{'a':>3}")
for value, spec in (("a", "d"), ("a", ".2f"), (5, "s"), (2.5, "d"), (True, "s")):
    try:
        print(format(value, spec))
    except ValueError as error:
        print(error)
