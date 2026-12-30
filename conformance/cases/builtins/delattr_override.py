# behaviour: builtins.object.__delattr__.override-is-called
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
