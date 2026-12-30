# behaviour: os.makedirs.creates-parents
import os

os.makedirs("a/b/c")
os.makedirs("a/b/c", exist_ok=True)
print(os.path.isdir("a/b/c"), os.listdir("a"))
try:
    os.makedirs("a/b/c")
except FileExistsError as error:
    print(error.errno, error.filename)
try:
    os.mkdir("x/y")
except FileNotFoundError as error:
    print(error)
