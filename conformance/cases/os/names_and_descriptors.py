# behaviour: os.path.abspath.starts-at-the-current-folder
# behaviour: os.curdir.is-a-dot
# behaviour: os.fdopen.makes-a-file-from-a-number
# behaviour: os.cpu_count.is-a-positive-number
# volatile: cwd
import os

print(os.path.abspath("a/../b//c.txt"), os.path.abspath("/x/./y/.."), os.path.abspath(""), os.path.abspath(os.curdir) == os.getcwd())
print(repr(os.curdir), os.path.join(os.curdir, "a"))
number = os.open("new.txt", os.O_WRONLY | os.O_CREAT, 0o600)
with os.fdopen(number, "w", encoding="utf-8") as file:
    print(file.fileno() == number, file.mode, file.write("caf\u00e9\n"))
try:
    os.close(number)
except OSError as error:
    print(type(error).__name__, error)
with os.fdopen(os.open("new.txt", os.O_RDONLY), "rb") as file:
    print(file.read())
count = os.cpu_count()
print(type(count).__name__, count > 0, count == os.cpu_count())
