# behaviour: shutil.rmtree.reports-what-it-cannot-remove
# A folder that cannot be opened stays, even when it is empty.
import os
import shutil


def tree(mode, *names):
    os.makedirs("top/locked")
    for name in names:
        with open("top/locked/" + name, "w"):
            pass
    os.chmod("top/locked", mode)


def clean():
    if os.path.exists("top/locked"):
        os.chmod("top/locked", 0o700)
    shutil.rmtree("top", ignore_errors=True)
    print("left:", os.path.exists("top"))


def onexc(function, path, error):
    print("onexc", function.__name__, path, type(error).__name__, error)


def onerror(function, path, info):
    print("onerror", function.__name__, path, info[0].__name__, info[1], type(info[2]).__name__)


for mode, names in ((0, ()), (0, ("a",)), (0o300, ()), (0o500, ("a",)), (0o400, ("a",))):
    print("mode", oct(mode), names)
    for path in "top/locked", "top":
        tree(mode, *names)
        try:
            shutil.rmtree(path)
        except OSError as error:
            print(type(error).__name__, error)
        print(os.path.exists("top/locked"), shutil.rmtree(path, ignore_errors=True))
        print(os.path.exists("top/locked"))
        shutil.rmtree(path, onexc=onexc)
        print(os.path.exists("top/locked"))
        shutil.rmtree(path, onerror=onerror)
        print(os.path.exists("top/locked"))
        shutil.rmtree(path, onerror=onerror, onexc=onexc)
        clean()

with open("file", "w"):
    pass
os.mkdir("folder")
os.symlink("folder", "link")
for path in "file", "link", "missing", b"missing":
    shutil.rmtree(path, onexc=onexc)
    try:
        shutil.rmtree(path)
    except OSError as error:
        print(type(error).__name__, error, repr(error.filename))
print(sorted(os.listdir()))
