# behaviour: builtins.object.__setattr__.override-is-called
# known-failure: a __setattr__ of the class is never called, and no error says so
# known-signature: stdout line 1: expected 'set size 4', got '5 5'
class Checked:
    def __setattr__(self, name, value):
        print("set", name, value)
        object.__setattr__(self, name, value * 2)


item = Checked()
item.size = 4
setattr(item, "width", 5)
item.size += 1
print(item.size, item.width)
