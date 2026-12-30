# behaviour: pickle.dump.writes-to-a-file
# behaviour: pickle.load.reads-one-object-from-a-file
# behaviour: pickle.load.leaves-the-rest-of-the-file
import io
import pickle
import tempfile


class Simple:
    def __init__(self, data):
        self.file = io.BytesIO(data)

    def read(self, size):
        return self.file.read(size)

    def readline(self):
        return self.file.readline()


value = [1, "abc", {"x": (1, 2.5)}, b"zz"]
for protocol in range(6):
    data = pickle.dumps(value, protocol) + b"rest"
    simple, memory = Simple(data), io.BytesIO(data)
    print(protocol, pickle.load(simple) == value, simple.file.read(), pickle.load(memory) == value, memory.read())

with tempfile.TemporaryFile() as file:
    for number in range(4):
        pickle.dump({"number": number, "text": "x" * (100000 * (number % 2))}, file, protocol=number + 1)
    file.write(b"tail")
    file.seek(0)
    for number in range(4):
        found = pickle.load(file)
        print(found["number"], len(found["text"]))
    print(file.read())
    try:
        pickle.load(file)
    except EOFError as error:
        print(type(error).__name__, error)

for action in (lambda: pickle.dump(1, 5), lambda: pickle.load(5), lambda: pickle.Pickler(5), lambda: pickle.Unpickler(5)):
    try:
        action()
    except TypeError as error:
        print(error)
