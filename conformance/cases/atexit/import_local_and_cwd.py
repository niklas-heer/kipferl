# behaviour: runtime.imports.atexit-callback-imports-local-module
# modes: run, built
# file: late.py "VALUE = 'from-late'\n"
# file: sub/marker.txt "ok\n"
import atexit
import os


def finish():
    import late

    print("late:", late.VALUE)
    print("cwd-end:", os.path.basename(os.getcwd()))
    print("marker:", open("marker.txt").read().strip())


atexit.register(finish)
os.chdir("sub")
print("main-done")
