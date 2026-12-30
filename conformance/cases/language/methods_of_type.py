# behaviour: syntax.Call.method-of-type-on-a-class
class Base:
    def name(self):
        return "base"


class Child(Base):
    pass


for cls in [Base, Child, int, object]:
    print([base.__name__ for base in cls.mro()], cls.mro() == type.mro(cls))
order = Child.mro
print(len(order()), len(type.mro(type)), Child.name(Child()))
for call in [lambda: type.mro(), lambda: Base.name()]:
    try:
        call()
    except TypeError as error:
        print(type(error).__name__)
