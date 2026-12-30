# behaviour: runtime.traceback.shows-the-cause
# behaviour: runtime.traceback.shows-the-handled-exception
# volatile: cwd
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 2: expected '  File "<cwd>/case.py", line 10, in convert', got '  File "case.py", line 10, in convert'
def read():
    raise KeyError("port")


def convert():
    try:
        read()
    except KeyError as error:
        print(type(error).__name__, error)
        raise ValueError("no port")


try:
    convert()
except ValueError as error:
    print(type(error).__name__, error)
    raise RuntimeError("cannot start") from error
