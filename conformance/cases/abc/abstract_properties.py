# behaviour: abc.abstractproperty.without-a-getter
import abc


def read(self):
    """The text of the getter."""
    return 1


def write(self, value):
    print("write", value)


def erase(self):
    print("erase")


class Base(abc.ABC):
    empty = abc.abstractproperty()
    built_in = abc.abstractproperty(len)
    only_doc = abc.abstractproperty(doc="only a text")
    only_write = abc.abstractproperty(None, write)
    all_four = abc.abstractproperty(read, write, erase, "own text")
    by_name = abc.abstractproperty(fget=read, fset=write, fdel=erase, doc="named")

    @abc.abstractproperty
    def decorated(self):
        """The text of decorated."""
        return "decorated"

    @decorated.setter
    def decorated(self, value):
        print("decorated", value)


print(sorted(Base.__abstractmethods__))
try:
    Base()
except TypeError as error:
    print(error)
print(Base.empty.fget, Base.empty.fset, Base.empty.fdel, Base.empty.__doc__)
print(Base.built_in.fget is len, Base.only_doc.__doc__, Base.only_write.fset is write)
print(Base.all_four.__doc__, Base.by_name.__doc__, Base.by_name.fdel is erase, Base.decorated.__doc__)
print(Base.decorated.fget(None), Base.decorated.fset(None, 2))
print(isinstance(Base.empty, property), abc.abstractproperty(read).__doc__)


class Part(Base):
    empty = 1
    built_in = property(lambda self: 5)


print(sorted(Part.__abstractmethods__))


class Whole(Part):
    only_doc = only_write = decorated = by_name = None

    @property
    def all_four(self):
        return super().all_four + 1

    @all_four.setter
    def all_four(self, value):
        Base.all_four.fset(self, value)

    @all_four.deleter
    def all_four(self):
        Base.all_four.fdel(self)


whole = Whole()
print(sorted(Whole.__abstractmethods__), whole.built_in, whole.all_four)
whole.all_four = 3
del whole.all_four


class Eraser(abc.ABC):
    @abc.abstractmethod
    def erase(self):
        print("base erase")

    gone = property(None, None, erase)


print(sorted(Eraser.__abstractmethods__))
Eraser.gone.fdel(None)
try:
    abc.abstractproperty(1, 2, 3, 4, 5)
except TypeError as error:
    print(type(error).__name__)
