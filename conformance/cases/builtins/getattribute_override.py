# behaviour: builtins.object.__getattribute__.override-is-called
class Logged:
    size = 3

    def __getattribute__(self, name):
        print("get", name)
        return object.__getattribute__(self, name)


item = Logged()
print(item.size, getattr(item, "size"))
