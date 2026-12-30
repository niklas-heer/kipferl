# behaviour: sys.stdout.buffer-shares-the-stream
# behaviour: sys.stdin.yields-lines
# stdin: "one\ntwo\nthree"
import sys

print(repr(sys.stdin.readline()), [line for line in sys.stdin], repr(sys.stdin.read()))
sys.stdout.write("text\n")
sys.stdout.flush()
print(sys.stdout.buffer.write(b"bytes\n"), sys.stdout.isatty(), sys.stdin.isatty())
print("to stderr", file=sys.stderr)
sys.stderr.writelines(["a\n", "b\n"])
