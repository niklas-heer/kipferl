# behaviour: syntax.Call.returns-the-new-object-whatever-init-does-with-self
class Rebinds:
    def __init__(self):
        self.value = 1
        self = 5


class Deletes:
    def __init__(self, value):
        self.value = value
        del self


class Returns:
    def __init__(self, *items):
        return items


print(Rebinds().value, Deletes(2).value)
for count in (2, 400):
    try:
        Returns(*range(count))
    except TypeError as error:
        print(type(error).__name__, error)
