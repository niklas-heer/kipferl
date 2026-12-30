# behaviour: fileinput.FileInput.wrong-options
# profiles: full
# file: a.txt "a1\na2\n"
import fileinput

for options in ({"mode": "w"}, {"openhook": 3}, {"inplace": True, "openhook": open}):
    try:
        print(fileinput.FileInput("a.txt", **options))
    except ValueError as error:
        print(type(error).__name__, error.args)
try:
    print(list(fileinput.FileInput(["a.txt", "none.txt"], encoding="utf-8")))
except FileNotFoundError as error:
    print(type(error).__name__, error.filename)
lines = fileinput.input("a.txt", encoding="utf-8")
print(repr(next(lines)))
try:
    fileinput.input("a.txt")
except RuntimeError as error:
    print(type(error).__name__, error.args)
