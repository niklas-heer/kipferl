# behaviour: syntax.Attribute.mro-of-a-class-lists-its-bases
class Base:
    pass


class Child(Base):
    pass


print(Child.__mro__, Child.mro(), Child.__bases__, Child.mro() == list(Child.__mro__))
print(int.__mro__, bool.__mro__, object.__mro__, object.__bases__)
print(Base in Child.__mro__, [cls.__name__ for cls in type(Child()).__mro__])
