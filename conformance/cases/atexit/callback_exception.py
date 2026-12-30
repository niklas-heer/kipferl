# behaviour: atexit.register.continues-after-callback-error
# volatile: traceback
# volatile: address
import atexit


def first():
    print("first")


def fail():
    raise ValueError("callback failed")


def third():
    print("third")


atexit.register(first)
atexit.register(fail)
atexit.register(third)
