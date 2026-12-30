# behaviour: builtins.type.mro.lists-the-class-and-its-bases
class Base:
    pass


class Child(Base):
    pass


print(type.mro(Child), type.mro(bool), type.mro(object), type.mro(ValueError))
