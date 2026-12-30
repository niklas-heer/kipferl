# behaviour: builtins.compile.errors-have-a-position
# behaviour: builtins.eval.errors-have-a-position
# behaviour: builtins.exec.errors-have-a-position
# behaviour: builtins.SyntaxError.filled-by-the-compiler
SOURCES = [
    "x = = 1",
    "first = 1\nsecond = 2 3\n",
    "def f(:\n    pass",
    "if x:\npass",
    "if x\n    pass",
    "for i in range(3):\n    print(i)\n  print()",
    "x = (1,\n",
    "x = 'abc",
    "return 5",
    "break",
    "f(a=1, 2)",
    "f() = 1",
    "x = 1 +",
    "5 = y",
    "print 'hello'",
    "gr\u00fc\u00dfe = = 1",
]

for source in SOURCES:
    try:
        compile(source, "folder/shop.py", "exec")
    except SyntaxError as error:
        print(repr(source))
        print(" ", type(error).__name__, error.args)
        print(" ", error.lineno, error.offset, error.end_lineno, error.end_offset, repr(error.text))
        print(" ", error.filename, "|", error)

for call in (eval, exec):
    try:
        call("1 +* 2")
    except SyntaxError as error:
        print(call.__name__, type(error).__name__, error.filename, error.lineno, error.offset, error.msg)
