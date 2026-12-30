# behaviour: syntax.Attribute.calls-get-set-and-delete-of-a-descriptor
# known-failure: descriptors are never called: the attribute is the descriptor object, and an assignment replaces it
# known-signature: stdout line 1: expected 'set -4', got '-4 False'
class Positive:
    def __get__(self, owner, owner_type=None):
        return "class" if owner is None else owner.stored

    def __set__(self, owner, value):
        print("set", value)
        owner.stored = abs(value)

    def __delete__(self, owner):
        print("delete")
        owner.stored = None


class Box:
    size = Positive()


box = Box()
box.size = -4
print(box.size, Box.size == "class")
del box.size
print(box.size == None)
