# behaviour: fileinput.input.changes-files-in-place
# profiles: full
# file: a.txt "a1\na2\n"
# file: b.txt "b1\n"
import fileinput

with fileinput.input(["a.txt", "b.txt"], inplace=True, encoding="utf-8") as lines:
    print(lines.lineno(), next(lines).upper(), end="")
    print(lines.lineno(), next(lines).upper(), lines.filename(), end="")
    print(lines.lineno(), next(lines).upper(), lines.filename())
    print(repr(next(lines, "end")))
with fileinput.input("b.txt", inplace=True, backup=".orig", encoding="utf-8") as lines:
    print("new", next(lines), next(lines, "end"))
print("done")
