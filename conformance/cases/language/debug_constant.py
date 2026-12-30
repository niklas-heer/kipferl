# behaviour: syntax.Name.debug-is-a-constant
# behaviour: builtins.eval.debug-is-a-constant
# behaviour: builtins.compile.nothing-binds-debug
print(__debug__, type(__debug__))
if __debug__:
    print("checks are on")


def check(value=__debug__):
    return value, [__debug__ for _ in range(2)]


print(check(), eval("__debug__", {"__debug__": 0}), f"{__debug__}")

SOURCES = [
    "__debug__ = 1", "__debug__ += 1", "__debug__: int = 1", "del __debug__", "a, __debug__ = 1, 2",
    "def f(__debug__): pass", "def f(*__debug__): pass", "def f(*, __debug__=1): pass", "lambda **__debug__: 1",
    "def __debug__(): pass", "class __debug__: pass", "f(__debug__=1)", "class A(__debug__=1): pass",
    "import __debug__", "import a as __debug__", "from a import __debug__", "from a import b as __debug__",
    "for __debug__ in a: pass", "[1 for __debug__ in a]", "with a as __debug__: pass", "(__debug__ := 1)",
    "try: pass\nexcept E as __debug__: pass", "match a:\n  case __debug__: pass", "a.__debug__ = 1",
    "print(a.__debug__)", "from __debug__ import a",
]
for source in SOURCES:
    try:
        compile(source, "case.py", "exec")
        print(repr(source), "is accepted")
    except SyntaxError as error:
        print(repr(source), type(error).__name__, error.msg, error.lineno, error.offset)
