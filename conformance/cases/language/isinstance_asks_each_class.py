# behaviour: builtins.isinstance.asks-the-object-once-for-each-class
import collections.abc
import typing
from abc import ABC


class Plain:
    pass


class Abstract(ABC):
    pass


class Implementation(Abstract):
    pass


@typing.runtime_checkable
class Runs(typing.Protocol):
    run: int


def proxy(base, *answers):
    class Proxy(base):
        looks = 0

        @property
        def __class__(self):
            answer = answers[self.looks % len(answers)]
            self.looks += 1
            if isinstance(answer, Exception):
                raise answer
            return answer

    return Proxy()


def show(value, classes):
    try:
        verdict = isinstance(value, classes)
    except (AttributeError, TypeError, ValueError) as error:
        verdict = type(error).__name__ + ": " + str(error)
    print(verdict, value.looks)


show(proxy(object, int), (str, int))
show(proxy(object, int, str), (str, int))
show(proxy(object, str, int), (str, int))
show(proxy(object, int), (str, (list, tuple), int))
show(proxy(object, int), str | int)
show(proxy(object, ValueError("no")), (str, object))
show(proxy(object, ValueError("no")), (object, str))
show(proxy(object, AttributeError("no")), (str, object))
show(proxy(object, 3), (str, int))
show(proxy(object, list), collections.abc.Sized)
show(proxy(object, list), int | collections.abc.Sized)
show(proxy(Implementation, int), Abstract)
show(proxy(Implementation, ValueError("no")), Abstract)
show(proxy(Implementation, AttributeError("no")), Abstract)
show(proxy(Implementation, 3), Abstract)
show(proxy(Implementation, int), Implementation)
show(proxy(Plain, int), (Plain, str))
show(proxy(object, bool), int)
show(proxy(object, Plain), Runs)
print(isinstance([], int | collections.abc.Sized), isinstance({}, int | (str | collections.abc.Sized)))
print(isinstance(3, str | collections.abc.Sized), isinstance((), (int, str | collections.abc.Sized)))

