# behaviour: pprint.pprint.wraps-text-and-bytes
# profiles: full
from pprint import pprint

pprint("word " * 40)
pprint(["line one\nline two\nand a very long third line that goes on and on and on for a while"])
pprint({"k": "word " * 30}, width=50)
pprint(b"bytes " * 30)
pprint([b"abc" * 20, bytearray(b"xyz" * 20)], width=30)
pprint({"é": "ü", "\n": "\t"})
pprint("short")
