# behaviour: io.StringIO.behaves-like-a-file
# behaviour: io.BytesIO.behaves-like-a-file
import io

text = io.StringIO("a\nb\n")
print(text.readline(), list(text), text.seek(0), text.read(1), text.tell())
text = io.StringIO()
print("x", 1, file=text)
print(repr(text.getvalue()), text.write("more"), text.closed)
text.writelines(["y\n", "z"])
print(repr(text.getvalue()))
data = io.BytesIO(b"abc")
print(data.read(2), data.write(b"XY"), data.getvalue(), data.seek(0), data.read())
data.close()
try:
    data.read()
except ValueError as error:
    print(error)
