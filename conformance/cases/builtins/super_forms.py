# behaviour: builtins.super.with-a-class-and-an-object
# behaviour: builtins.super.in-properties-and-nested-functions
# behaviour: builtins.super.text-and-attributes
class Base:
    label = "base"

    def __init__(self, value=0):
        self.value = value

    def describe(self):
        return ("Base", type(self).__name__)

    @classmethod
    def create(cls):
        return ("Base", cls.__name__)

    @staticmethod
    def fixed():
        return "fixed"

    @property
    def size(self):
        return self.value


class Middle(Base):
    label = "middle"

    def __new__(cls, *values):
        print("new", cls.__name__)
        return super().__new__(cls)

    def describe(self):
        return ("Middle",) + super().describe()

    @classmethod
    def create(cls):
        return ("Middle",) + super().create()

    def create_from_object(self):
        return super().create(), super().fixed(), super().label

    @classmethod
    def look_up(cls, value):
        return super().label, super().fixed(), super().describe(value), type(super().size).__name__

    @property
    def size(self):
        return super().size + 1

    def nested(self):
        def inner(me):
            return super().describe()

        return inner(self), (lambda: super(Middle, self).describe())()

    def show(self):
        parent = super()
        return repr(parent), type(parent).__name__, parent.__thisclass__.__name__, parent.__self_class__.__name__, parent.__self__ is self


class Last(Middle):
    def describe(self):
        return ("Last",) + super().describe()

    @classmethod
    def create(cls):
        return ("Last",) + super().create()


value = Last(3)
print(value.describe(), Last.create(), value.create())
print(value.create_from_object(), Last.look_up(value), value.size, value.nested(), value.show())
print(super(Last, value).describe(), super(Middle, value).describe(), super(Last, Last).create(), super(Middle, Last).create())
for action in (
    lambda: super(Middle, 5),
    lambda: super(Last, Middle),
    lambda: super(Middle, value).missing,
    lambda: super(Middle, Last).missing,
):
    try:
        print(action())
    except (TypeError, AttributeError) as error:
        print(type(error).__name__, error)
