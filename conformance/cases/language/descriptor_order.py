# behaviour: syntax.Attribute.data-descriptor-before-instance-before-plain-descriptor
class Plain:
    def __get__(self, owner, owner_type=None):
        return "plain"


class Data(Plain):
    def __set__(self, owner, value):
        owner.__dict__["kept"] = value


class OnlySet:
    def __set__(self, owner, value):
        owner.__dict__["only_set"] = value * 2


class OnlyDelete:
    def __delete__(self, owner):
        print("delete")


class Box:
    plain, data, only_set, only_delete = Plain(), Data(), OnlySet(), OnlyDelete()


class Small(Box):
    pass


for box in (Box(), Small()):
    print(box.plain, box.data, type(box.only_set).__name__)
    box.plain = 1
    box.__dict__["data"] = 2
    print(box.plain, box.data, box.__dict__)
    box.data, box.only_set = 3, 4
    print(box.data, box.only_set, box.__dict__)
    del box.only_delete, box.plain
    print(box.plain)
    for change in (lambda: setattr(box, "only_delete", 1), lambda: delattr(box, "data")):
        try:
            change()
        except AttributeError as error:
            print(type(error).__name__, error)
