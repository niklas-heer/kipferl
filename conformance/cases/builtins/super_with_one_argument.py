# behaviour: builtins.super.one-argument-waits-for-an-object
class Base:
    def hello(self):
        return f"Base.hello of {type(self).__name__}"

    @property
    def size(self):
        return 5


class Child(Base):
    def hello(self):
        return "Child, then " + self.__above.hello()

    @property
    def size(self):
        return self.__above.size + 1


Child._Child__above = super(Child)


class Grandchild(Child):
    pass


unbound = super(Child)
print(unbound, type(unbound))
print(unbound.__thisclass__, unbound.__self__, unbound.__self_class__)
print(Child().hello(), Child().size)
print(Grandchild().hello(), Grandchild().size)
print(Child._Child__above)
bound = unbound.__get__(Child(), Child)
print(bound.hello(), bound.size)
print(unbound.__get__(None, Child) is unbound)

for work in (lambda: unbound.hello, lambda: super(1), lambda: super(Child, 1), lambda: unbound.__get__(Base())):
    try:
        work()
    except (AttributeError, TypeError) as error:
        print(type(error).__name__, error)
