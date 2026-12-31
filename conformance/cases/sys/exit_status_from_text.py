# behaviour: sys.exit.prints-text-and-ends-with-1
# behaviour: sys.stderr.stays-apart-from-the-output
import sys

print("to the output")
print("to the errors", file=sys.stderr)
sys.stderr.write("written\n")
for status in (None, 0, 3, "text", True, 2.5):
    try:
        sys.exit(status)
    except SystemExit as stop:
        print(repr(stop.code), stop.args)
try:
    sys.exit()
except SystemExit as stop:
    print(repr(stop.code), stop.args)
try:
    print("last step")
finally:
    print("clean up")
    sys.exit("error: could not read the file")
