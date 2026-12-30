# behaviour: builtins.SyntaxError.fields-from-the-second-argument
# behaviour: builtins.IndentationError.fields-from-the-second-argument
# behaviour: builtins.TabError.fields-from-the-second-argument
FIELDS = "msg filename lineno offset text end_lineno end_offset print_file_and_line".split()


def show(error):
    print(type(error).__name__, error.args, [getattr(error, name) for name in FIELDS], str(error))


for kind in (SyntaxError, IndentationError, TabError):
    show(kind())
    show(kind("wrong"))
    show(kind("wrong", ("folder/a.py", 3, 4, "x = = 1")))
    show(kind("wrong", ["a.py", 3, 4, "x = = 1", 3, 5]))
    show(kind("wrong", (None, 7, None, None)))
    show(kind("wrong", "a.py", 3))

for details in (("a.py", 1), (), ("a.py", 1, 2, "x", 3), 5):
    try:
        SyntaxError("wrong", details)
    except (TypeError, IndexError) as error:
        print(type(error).__name__, error)

error = SyntaxError("wrong")
error.lineno = 12
error.filename = "folder/b.py"
error.msg = "other"
show(error)
del error.lineno
print(error.lineno, error)
