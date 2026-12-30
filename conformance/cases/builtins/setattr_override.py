# behaviour: builtins.object.__setattr__.override-is-called
class Checked:
    def __setattr__(self, name, value):
        print("set", name, value)
        object.__setattr__(self, name, value * 2)


item = Checked()
item.size = 4
setattr(item, "width", 5)
item.size += 1
print(item.size, item.width)
