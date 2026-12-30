# behaviour: fileinput.input.lines-and-positions
# profiles: full
# file: a.txt "a1\na2\n"
# file: empty.txt ""
# file: b.txt "b1\nb2"
import fileinput

for line in fileinput.input(["a.txt", "empty.txt", "b.txt"], encoding="utf-8"):
    print(fileinput.filename(), fileinput.lineno(), fileinput.filelineno(), fileinput.isfirstline(), fileinput.isstdin(), repr(line))
print(fileinput.filename(), fileinput.lineno())
fileinput.close()
try:
    print(fileinput.filename())
except RuntimeError as error:
    print(type(error).__name__, error.args)
