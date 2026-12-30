# behaviour: fileinput.FileInput.nextfile-and-readline
# profiles: full
# file: a.txt "a1\na2\n"
# file: b.txt "b1\nb2\n"
# file: c.txt "c1\n"
import fileinput

with fileinput.FileInput(files=("a.txt", "b.txt", "c.txt"), encoding="utf-8") as lines:
    for line in lines:
        print(lines.filename(), lines.filelineno(), repr(line))
        if lines.isfirstline():
            lines.nextfile()
with fileinput.FileInput("a.txt", encoding="utf-8") as lines:
    print(repr(lines.readline()), lines.fileno() > 2, list(lines), repr(lines.readline()), lines.fileno())
with fileinput.FileInput(["a.txt", "c.txt"], mode="rb") as lines:
    print(list(lines))
