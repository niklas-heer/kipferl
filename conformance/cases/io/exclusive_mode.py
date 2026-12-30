# behaviour: builtins.open.mode-x-refuses-existing-files
# file: a.txt "x"
try:
    open("a.txt", "x")
except FileExistsError as error:
    print(error, error.errno, error.filename)
with open("b.txt", "x") as file:
    print(file.write("new"), file.mode, file.name, file.closed)
print(file.closed)
try:
    open("missing/c.txt", "w")
except FileNotFoundError as error:
    print(error)
try:
    open(".", "r")
except IsADirectoryError as error:
    print(error)
try:
    open("a.txt", "rw")
except ValueError as error:
    print(error)
