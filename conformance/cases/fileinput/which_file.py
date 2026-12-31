# behaviour: fileinput.filename.is-the-file-of-the-last-line
# behaviour: fileinput.isstdin.is-true-for-a-dash
# profiles: full
# file: a.txt "one\ntwo\n"
# file: empty.txt ""
# file: b.txt "three"
# stdin: "typed\n"
import fileinput

for line in fileinput.input(["a.txt", "empty.txt", "-", "b.txt"]):
    print(fileinput.filename(), fileinput.isstdin(), fileinput.filelineno(), repr(line))
print(fileinput.filename(), fileinput.isstdin())
fileinput.close()
try:
    fileinput.filename()
except RuntimeError as error:
    print(error)
