# behaviour: syntax.With.finds-both-methods-before-the-block-runs
class OnlyEnter:
    __enter__ = len


class OnlyExit:
    __exit__ = len


class Changing:
    def __enter__(self):
        Changing.__exit__ = None
        return "entered"

    def __exit__(self, *error):
        print("first __exit__", len(error))
        return True


for manager in (OnlyEnter(), OnlyExit()):
    try:
        with manager:
            pass
    except TypeError as error:
        print(type(error).__name__, error)
with Changing() as value:
    print(value)
    raise KeyError(value)
