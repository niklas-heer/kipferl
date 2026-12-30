# behaviour: syntax.Attribute.descriptor-gets-none-and-the-class
class Where:
    def __get__(self, owner, owner_type=None):
        return owner is None, owner_type.__name__


class Base:
    where = Where()


class Child(Base):
    def through_super(self):
        return super().where

    @classmethod
    def from_class(cls):
        return super().where


print(Base.where, Child.where, Child().where, getattr(Child, "where"))
print(Child().through_super(), Child.from_class(), super(Child, Child()).where)
Base.where = "replaced"
print(Child.where, Child().where)
