# behaviour: types.MethodType.compares-and-hashes-by-object
import types


class Button:
    def __init__(self, name):
        self.name = name

    def __eq__(self, other):
        return True

    def press(self):
        "Press it."
        return self.name


first, second = Button("first"), Button("second")
print(first.press == first.press, first.press == second.press, first.press != second.press)
print(first == second)
listeners = {first.press, second.press, first.press}
listeners.discard(first.press)
print([listener() for listener in listeners])
print(hash(first.press) == hash(types.MethodType(Button.press, first)))
print({first.press: 1}[first.press], first.press.__eq__(5))
print(first.press.__name__, first.press.__qualname__, first.press.__doc__, first.press.__self__ is first)
items = []
print(items.append == items.append, items.append == [].append, len({items.append, items.append}))
try:
    first.press.missing
except AttributeError as error:
    print(type(error).__name__, error)
