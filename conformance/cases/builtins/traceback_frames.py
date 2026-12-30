# behaviour: runtime.traceback.names-file-line-and-function
# volatile: cwd
# known-failure: the frame of the program itself has no ', in <module>'
# known-signature: stderr line 2: expected '  File "<cwd>/case.py", line 16, in <module>', got '  File "case.py", line 16'
def outer(value):
    inner(value)


def inner(value):
    raise ValueError("no", value)


class Tool:
    def start(self):
        outer(3)


Tool().start()
