# behaviour: os.pipe.connects-two-descriptors
import os

reader, writer = os.pipe()
print(os.write(writer, b"hello"))
os.close(writer)
print(os.read(reader, 3), os.read(reader, 100), os.read(reader, 100))
os.close(reader)
try:
    os.read(reader, 1)
except OSError as error:
    print(error)
