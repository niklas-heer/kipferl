# behaviour: builtins.OSError.takes-any-number-of-positional-arguments-only


class Named(OSError):
    def __init__(self, *, name):
        self.name = name


def show(call):
    try:
        error = call()
    except TypeError as problem:
        print(problem)
    else:
        print(type(error).__name__, error.args, error.errno, error.filename)


show(lambda: OSError())
show(lambda: OSError(5))
show(lambda: OSError(2, "message"))
show(lambda: OSError(1, 2, 3))
show(lambda: OSError(1, 2, 3, 4, 5, 6))
show(lambda: OSError(1, message="x"))
show(lambda: FileNotFoundError(message="x"))
print(Named(name="kept").name)
