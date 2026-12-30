# behaviour: builtins.BlockingIOError.counts-the-written-characters
import errno
import pickle


def show(function):
    try:
        print(function())
    except (AttributeError, TypeError) as error:
        print(type(error).__name__)


error = BlockingIOError(errno.EAGAIN, "try again", 5)
print(error.characters_written, error.filename, error.args, error)
print(BlockingIOError(errno.EAGAIN, "try again", "name").filename)
print(OSError(errno.EAGAIN, "try again", 7).characters_written)
print(OSError(errno.ENOENT, "missing", 7).filename)
show(lambda: BlockingIOError(errno.EAGAIN, "try again").characters_written)
show(lambda: OSError(errno.ENOENT, "missing", 7).characters_written)
show(lambda: BlockingIOError(errno.EAGAIN, "try again", 1.5))
error.characters_written = 9
print(error.characters_written)
del error.characters_written
show(lambda: error.characters_written)
print(pickle.loads(pickle.dumps(BlockingIOError(errno.EAGAIN, "try again", 5))).characters_written)
