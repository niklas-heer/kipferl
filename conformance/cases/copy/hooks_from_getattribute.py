# behaviour: copy.copy.finds-hooks-that-getattribute-gives
# behaviour: copy.deepcopy.finds-hooks-that-getattribute-gives
# behaviour: pickle.dumps.finds-hooks-that-getattribute-gives
# behaviour: builtins.object.__getattribute__.reads-attributes-past-the-hook-of-the-class
import copy
import pickle


class Item:
    """Leaves its draft out of every copy."""

    def __getattribute__(self, name):
        if name == "__getstate__":
            return lambda: {"title": self.title, "draft": "left out"}
        return object.__getattribute__(self, name)

    def __setstate__(self, state):
        self.title, self.draft = state["title"], state["draft"]

    def show(self):
        return self.title, self.draft


item = Item()
item.title = "a"
item.draft = True
print(copy.copy(item).show(), copy.deepcopy(item).show())
for protocol in range(6):
    print(protocol, pickle.loads(pickle.dumps(item, protocol)).show())


class Replaced:
    def __getattribute__(self, name):
        if name == "__reduce_ex__":
            return lambda protocol: (list, ((protocol,),))
        return object.__getattribute__(self, name)


print(copy.copy(Replaced()), copy.deepcopy(Replaced()))
print([pickle.loads(pickle.dumps(Replaced(), protocol)) for protocol in range(6)])


class OnlyReduce:
    # `object.__reduce_ex__` asks for this one too, but only a class can replace it.
    def __getattribute__(self, name):
        if name == "__reduce__":
            asked.append(name)
        return object.__getattribute__(self, name)


asked = []
print(type(copy.copy(OnlyReduce())).__name__, type(copy.deepcopy(OnlyReduce())).__name__, asked)


class Watched:
    def __setstate__(self, state):
        print(state)

    def __getattribute__(self, name):
        if name.startswith("__"):
            asked.append(name)
        return object.__getattribute__(self, name)


watched = Watched()
watched.value = 1
for action in (copy.copy, copy.deepcopy, pickle.dumps, lambda value: pickle.dumps(value, 0)):
    asked = []
    action(watched)
    print(asked)

# Attributes of the object itself count for some of the hooks.
for name, hook in (
    ("__reduce_ex__", lambda *given: (list, ())),
    ("__getstate__", lambda: {"from": "getstate"}),
    ("__reduce__", tuple),
    ("__getnewargs__", tuple),
):
    class Plain:
        pass

    plain = Plain()
    setattr(plain, name, hook)
    copied = copy.copy(plain)
    print(name, copied == [] or sorted(copied.__dict__))
