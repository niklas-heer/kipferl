# behaviour: builtins.super.passes-on-the-class-in-a-class-method
# known-failure: super() in a class method passes the parent class on instead of the class it was called for
# known-signature: stdout line 3: expected 'Child Grandchild', got 'Base Base'
class Base:
    @classmethod
    def create(cls):
        return cls.__name__

    def __init_subclass__(cls):
        print("subclass", cls.__name__)


class Child(Base):
    @classmethod
    def create(cls):
        return super().create()


class Grandchild(Child):
    def __init_subclass__(cls):
        super().__init_subclass__()


print(Child.create(), Grandchild.create())


class Last(Grandchild):
    pass


print(Last.create())
