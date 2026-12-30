# behaviour: builtins.type.module-of-builtins
for value in [int, str, list, dict, set, tuple, bytes, bytearray, float, bool, type, object, range,
              zip, frozenset, property, BaseException, ValueError, KeyError, type(None)]:
    print(value.__name__, value.__module__)
print(len.__module__, print.__module__, sorted.__module__)


class Local:
    pass


class Named(Exception):
    pass


print(Local.__module__, Local().__module__, Named.__module__, Named("x").__module__)
try:
    print((1).__module__)
except AttributeError as error:
    print(type(error).__name__, error.args)
