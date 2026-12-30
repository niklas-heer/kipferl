# behaviour: runtime.traceback.names-file-line-and-function
# volatile: cwd
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 2: expected '  File "<cwd>/case.py", line 16, in <module>', got '  File "case.py", line 16, in <module>'
def outer(value):
    inner(value)


def inner(value):
    raise ValueError("no", value)


class Tool:
    def start(self):
        outer(3)


Tool().start()
