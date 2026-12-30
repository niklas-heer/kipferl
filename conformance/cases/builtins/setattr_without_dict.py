# behaviour: builtins.setattr.object-without-attributes
# behaviour: builtins.delattr.object-without-attributes
for action in (lambda: setattr(5, "size", 1), lambda: setattr([], "append", 1), lambda: delattr("a", "size"), lambda: setattr(None, "size", 1)):
    try:
        print(action())
    except AttributeError as error:
        print(type(error).__name__, error)
