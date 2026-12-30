# behaviour: syntax.ClassDef.del-method-runs-when-the-object-goes
# known-failure: a __del__ of the class is never called, and no error says so
# known-signature: stdout line 2: expected 'remove inside', got 'end'
class Folder:
    def __init__(self, name):
        self.name = name

    def __del__(self):
        print("remove", self.name)


def work():
    folder = Folder("inside")
    print("work in", folder.name)


work()
folder = Folder("first")
folder = Folder("second")
del folder
print("end")
