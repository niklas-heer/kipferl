# behaviour: syntax.JoinedStr.evaluates-expressions-from-left-to-right
# behaviour: syntax.JoinedStr.applies-nested-format-specs
# behaviour: syntax.JoinedStr.joins-with-plain-text-around-it
def note(value):
    print("eval", value)
    return value


print(f"{note(1)} and {note('two')}" f"{note(3.0)!r}" " plain {braces}")
name, width, table = "Ada", 8, {"key": [1, 2]}
print(f"[{name:>{width}}] [{name:*^{width + 1}}] [{name!r:<{width}}] [{name:.2}]")
print(f"{table['key'][1]} {table["key"][0]} {len(name) + 1} {name and 'yes'}")
print(f"{{literal}} {{{name}}} {'{'}")
print(f"{3.14159:.2f} {1234567:,} {255:#x} {255:08b} {0.256:.1%} {-5:+d} {5: d} {1e10:g}")
print(f"{None} {True} {[1, 'a']} {(1,)} {'':5}|")
print(f"""first {name}
second {
    name.upper()
}""")
print(rf"\d{name}\n", f"tab\there", f"" == "")


class Point:
    def __format__(self, spec):
        return f"<{spec}>"

    def __str__(self):
        return "text"

    def __repr__(self):
        return "Point()"


print(f"{Point()} {Point():a b} {Point()!s} {Point()!r:>9} {Point():{'x'}y}")
for value, spec in (("a", "d"), (1.5, "d"), ([], ">5"), (3, "zz")):
    try:
        print(f"{value:{spec}}")
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
