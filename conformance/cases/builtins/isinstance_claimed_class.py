# behaviour: builtins.isinstance.believes-the-class-that-an-object-names
class Real:
    pass


class ByProperty:
    __class__ = property(lambda self: Real)


class Inherited(ByProperty):
    pass


class ForMissingNames:
    def __getattr__(self, name):
        return Real


class Failing:
    @property
    def __class__(self):
        raise ValueError("no class")


print(ForMissingNames().anything is Real, Inherited().__class__ is Real)
for value in (ByProperty(), Inherited(), ForMissingNames(), Real(), 1):
    print(isinstance(value, Real), isinstance(value, (Real, int)))
print(isinstance(ByProperty(), ByProperty), isinstance(Real().__dict__, dict))
try:
    isinstance(Failing(), Real)
except ValueError as error:
    print(error)
