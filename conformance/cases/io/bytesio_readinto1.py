# behaviour: io.BytesIO.readinto1.fills-a-buffer
import io
import tempfile

first, second = io.BytesIO(b"abcdefg"), io.BytesIO(b"abcdefg")
for name, memory, read in [("readinto", first, first.readinto), ("readinto1", second, second.readinto1)]:
    target = bytearray(3)
    print(name, read(target), target, memory.tell(), read(bytearray()), read(target), target, read(target), target, read(target), target)
    for arguments in [(), (1,), (b"abc",), ("abc",), (None,), (target, 3)]:
        try:
            print(read(*arguments))
        except TypeError as error:
            print(error)
    memory.close()
    try:
        read(target)
    except ValueError as error:
        print(error)

for size in (100, 2):
    with tempfile.SpooledTemporaryFile(max_size=size) as file:
        file.write(b"0123456")
        file.seek(1)
        target = bytearray(4)
        print(size, file.readinto1(target), target, file.readinto(target), target, file.readinto1(target))
