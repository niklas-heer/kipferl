# behaviour: array.array.is-written-to-a-file-as-its-memory
# behaviour: array.array.can-be-joined-and-searched-as-bytes
import base64
import io
import os
import struct
import tempfile
from array import array

numbers = array("H", [1, 2, 258])
raw = numbers.tobytes()
with tempfile.TemporaryDirectory() as folder:
    path = os.path.join(folder, "numbers.bin")
    with open(path, "wb") as file:
        print(file.write(numbers))
    with open(path, "rb") as file:
        print(file.read() == raw)
memory = io.BytesIO(numbers)
print(memory.getvalue() == raw, memory.write(numbers))
print(b"" + numbers == raw, bytearray(b"x") + numbers == b"x" + raw, b"-".join([numbers, b"x"]) == raw + b"-x")
print(numbers in raw, raw.find(numbers), raw.startswith(numbers), (raw + b"z").replace(numbers, b"q"), b"%b" % numbers == raw)
print(base64.b64encode(numbers) == base64.b64encode(raw), struct.unpack("=3H", numbers), int.from_bytes(numbers, "big") == int.from_bytes(raw, "big"))
print(b"" + array("d", [0.5]) == struct.pack("=d", 0.5), b"a" + array("b", [-1]) + array("B"))


class NotAnArray:
    pass


try:
    b"" + NotAnArray()
except TypeError as error:
    print(error)
