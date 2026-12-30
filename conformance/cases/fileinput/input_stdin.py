# behaviour: fileinput.input.standard-input
# profiles: full
# file: a.txt "a1\n"
# stdin: "one\ntwo\n"
# argv: a.txt -
import fileinput

for line in fileinput.input(encoding="utf-8"):
    print(fileinput.filename(), fileinput.isstdin(), fileinput.lineno(), repr(line))
