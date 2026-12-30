# behaviour: builtins.OSError.args-without-a-file-name
def show(error):
    print(type(error).__name__, error.args, error.errno, error.strerror, error.filename, error.filename2, "|", error)


for given in ((2, "gone", None), (2, "gone", "a.txt"), (2, "gone", "a.txt", None, "b.txt"), (2, "gone", None, None, None), (2, "gone"), (2,)):
    show(OSError(*given))

show(FileNotFoundError(2, "gone", None))
show(BlockingIOError(11, "later", None))


class Own(OSError):
    pass


show(Own(2, "gone", None))
show(Own(2, "gone", "a.txt"))
