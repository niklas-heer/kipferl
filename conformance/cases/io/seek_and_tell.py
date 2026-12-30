# behaviour: io.TextIOWrapper.seek.returns-to-a-told-position
# file: a.txt "one\ntwo\nthree\n"
import io

with open("a.txt") as file:
    first = file.readline()
    position = file.tell()
    rest = file.read()
    file.seek(position)
    print(repr(first), position, file.read() == rest, repr(file.read()))
    print(type(file) is io.TextIOWrapper, file.readable(), file.writable(), file.seekable())
with open("a.txt", "r+b") as file:
    print(file.seek(-6, 2), file.read(), file.seek(0), file.write(b"ONE"), file.tell(), file.truncate(7))
print(open("a.txt").read())
