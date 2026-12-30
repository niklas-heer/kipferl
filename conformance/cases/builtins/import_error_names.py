# behaviour: builtins.ImportError.name.comes-from-the-keyword
# behaviour: builtins.ImportError.path.comes-from-the-keyword
# behaviour: builtins.ImportError.msg.is-the-only-argument
# behaviour: builtins.ModuleNotFoundError.name.is-the-missing-module
class Missing(ImportError):
    def __init__(self, tool, *, hint):
        super().__init__(f"{tool} is missing", name=tool)
        self.hint = hint


for kind in (ImportError, ModuleNotFoundError):
    for error in (kind("a", name="b", path="c"), kind("a", "b"), kind(), kind("a"), kind("a", name=None)):
        print(error.name, error.path, error.msg, error.args, str(error), repr(error))
error = Missing("git", hint="install it")
print(error, error.name, error.path, error.hint, error.args)
try:
    import not_there
except ImportError as error:
    print(type(error).__name__, error.name, error.path, error.msg, error.args)
try:
    import not_there.inner
except ImportError as error:
    print(type(error).__name__, error.name, error.path, error.msg, error.args)
