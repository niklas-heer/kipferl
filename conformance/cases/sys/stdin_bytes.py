# behaviour: sys.stdin.buffer-reads-bytes
# stdin: "abc\ndef\n"
import sys

print(sys.stdin.buffer.read(2), sys.stdin.buffer.readline(), sys.stdin.buffer.read())
