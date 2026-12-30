# behaviour: syntax.Attribute.calls-get-of-a-descriptor
# known-failure: descriptors are never called: the attribute is the descriptor object
# known-signature: stdout line 1: expected 'True True', got 'False False'
class Doubled:
    def __get__(self, owner, owner_type=None):
        return owner.base * 2


class Box:
    base = 4
    size = Doubled()


box = Box()
print(box.size == 8, getattr(box, "size") == 8)
