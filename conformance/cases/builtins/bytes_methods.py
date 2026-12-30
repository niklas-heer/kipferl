# behaviour: builtins.bytes.has-the-search-and-split-methods
# known-failure: bytes has none of the methods of text such as search, split and join, decode the bytes to text first
# known-signature: AttributeError: 'bytes' object has no attribute 'strip'
# known-about: builtins.bytes.strip, builtins.bytes.split, builtins.bytes.find, builtins.bytes.replace, builtins.bytes.join, builtins.bytes.startswith, builtins.bytes.endswith, builtins.bytes.count, builtins.bytes.partition, builtins.bytes.splitlines, builtins.bytes.upper
line = bytes(b" key: a,b\r\n")
print(line.strip(), line.split(b":"), line.find(b"a"), line.replace(b",", b";"), b"-".join([b"a", b"b"]))
print(line.startswith(b" key"), line.endswith(b"\n"), line.upper(), line.count(b","), line.partition(b": "), line.splitlines())
