# behaviour: builtins.isinstance.tells-built-in-functions-from-others
# behaviour: builtins.isinstance.takes-two-arguments-by-position
import collections.abc
import types


class Plain:
    def method(self):
        pass


def function():
    pass


kinds = (types.FunctionType, types.BuiltinFunctionType, types.MethodType, collections.abc.Callable, object, int, float, bool, Plain, (str, int))
for value in (function, open, len, Plain.method, Plain().method, [].append, "a".join, True, 1):
    print([isinstance(value, kind) for kind in kinds])
print(isinstance(1, (Plain, (str, (int,)))), isinstance((), (int, (tuple,))), isinstance(1, int | str), isinstance(1, (str, int | Plain)))
print(issubclass(bool, int), issubclass(int, bool), function(), Plain().method())


def show(call):
    try:
        print(call())
    except TypeError as error:
        print(error)


for call in (
    lambda: isinstance(), lambda: isinstance(1), lambda: isinstance(1, int, 3), lambda: isinstance(1, class_or_tuple=int),
    lambda: issubclass(int), lambda: issubclass(1, int), lambda: isinstance(1, (str, 2)), lambda: isinstance(1, (int, 2)),
    lambda: object().__reduce_ex__(), lambda: object().__reduce_ex__(1, 2), lambda: object().__reduce__(1), lambda: object().__getstate__(1),
    lambda: ValueError().__setstate__(), lambda: ValueError().__setstate__(3), lambda: ValueError().__setstate__({}, 1),
):
    show(call)
