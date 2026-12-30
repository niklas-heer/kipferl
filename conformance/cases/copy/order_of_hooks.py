# behaviour: copy.copy.asks-the-hooks-in-order
# behaviour: copy.deepcopy.asks-the-hooks-in-order
import copy
import copyreg

asked = []


class Plain:
    pass


class Reduced:
    def __reduce_ex__(self, protocol):
        asked.append(("reduce_ex", protocol))
        return Plain, ()

    def __reduce__(self):
        asked.append("reduce")
        return Plain, ()


class Copied(Reduced):
    def __copy__(self):
        return "copied"

    def __deepcopy__(self, memo):
        return "deep", type(memo).__name__


class OnInstance(Reduced):
    def __init__(self):
        self.__copy__ = "ignored"
        self.__deepcopy__ = lambda memo: "deep from the instance"


class NoReduceEx(Reduced):
    __reduce_ex__ = None


class Registered(Reduced):
    pass


class RegisteredAndCopied(Copied):
    pass


copyreg.pickle(Registered, lambda value: (dict, ((("by", "table"),),)))
copyreg.pickle(RegisteredAndCopied, dict)

for kind in (Reduced, Copied, OnInstance, NoReduceEx, Registered, RegisteredAndCopied):
    for make in (copy.copy, copy.deepcopy):
        result = make(kind())
        print(kind.__name__, make.__name__, type(result).__name__ if isinstance(result, Plain) else result, asked)
        asked.clear()
