# behaviour: builtins.dict.popitem.finds-keys-that-are-not-equal-to-themselves
class Raises:
    def __hash__(self):
        return 1

    def __eq__(self, other):
        raise ValueError("compared")


class Never:
    def __hash__(self):
        return 1

    def __eq__(self, other):
        return False


class Changes:
    code = 1

    def __hash__(self):
        return self.code


for value in (Raises(), Never()):
    try:
        print(value == 1)
    except ValueError as error:
        print(type(error).__name__, error)
print({Raises(): "raises"}.popitem()[1], {float("nan"): "nan"}.popitem()[1])
names = {Never(): "first", Never(): "second"}
print(names.popitem()[1], names.popitem()[1], names)
key = Changes()
names = {"before": 0, key: 1, "after": 2}
key.code = 2
print(names.popitem(), names.popitem()[1], names.popitem(), names)
names.update(new=1)
print(names)
