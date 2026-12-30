# behaviour: builtins.object.__setattr__.endless-recursion-is-an-error
class Reads:
    def __getattribute__(self, name):
        return self.other


class Falls:
    def __getattr__(self, name):
        return self.other


class Stores:
    def __setattr__(self, name, value):
        self.other = value


class Descriptor:
    def __get__(self, owner, owner_type=None):
        return owner.value


class Uses:
    value = Descriptor()


for action in (lambda: Reads().a, lambda: Falls().a, lambda: setattr(Stores(), "a", 1), lambda: Uses().value):
    try:
        action()
    except RecursionError as error:
        print(type(error).__name__)
