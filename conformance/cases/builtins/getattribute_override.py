# behaviour: builtins.object.__getattribute__.override-is-called
# known-failure: a __getattribute__ of the class is never called, and no error says so
# known-signature: stdout line 1: expected 'get size', got '3 3'
class Logged:
    size = 3

    def __getattribute__(self, name):
        print("get", name)
        return object.__getattribute__(self, name)


item = Logged()
print(item.size, getattr(item, "size"))
