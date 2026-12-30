# behaviour: builtins.object.__delattr__.override-is-called
# known-failure: a __delattr__ of the class is never called, and no error says so
# known-signature: stdout line 1: expected 'delete size', got "AttributeError 'Checked' object has no attribute 'size'"
# known-about: builtins.object.__delattr__
class Checked:
    def __delattr__(self, name):
        print("delete", name)
        object.__delattr__(self, name)


item = Checked()
item.size, item.width = 4, 5
del item.size
delattr(item, "width")
try:
    print(item.size)
except AttributeError as error:
    print(type(error).__name__, error)
