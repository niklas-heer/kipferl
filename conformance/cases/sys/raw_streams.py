# behaviour: sys.TextIO.buffer.takes-and-gives-bytes
# stdin: b"\xff\x00raw\nline two\n"
import sys

print(sys.stdin.buffer.readline(), sys.stdin.buffer.read(4), sys.stdin.buffer.read())
print("text first", flush=True)
print(sys.stdout.buffer.write(b"caf\xc3\xa9\n"), file=sys.stderr)
sys.stdout.buffer.flush()
print("text last")
try:
    sys.stdout.buffer.write("text")
except TypeError as error:
    print(error)
