# behaviour: syntax.ClassDef.special-method-can-be-a-descriptor
import types


class Counted:
    def __init__(self, function):
        self.function = function
        self.bound = 0

    def __get__(self, owner, owner_type=None):
        self.bound += 1
        return types.MethodType(self.function, owner)


class Fixed:
    def __call__(self, *arguments):
        return len(arguments)


class Box:
    __len__ = Counted(lambda self: self.size)
    __init__ = Counted(lambda self, *sizes: setattr(self, "size", len(sizes)))
    __add__ = Counted(lambda self, other: other)
    __eq__ = Counted(lambda self, other: True)
    __hash__ = Counted(lambda self: 5)
    __getitem__ = Counted(lambda self, key: key)
    __contains__ = Counted(lambda self, item: item)
    __bool__ = Counted(lambda self: False)
    __format__ = Counted(lambda self, spec: "<" + spec + ">")
    __repr__ = Counted(lambda self: "Box!")
    __pos__ = Counted(lambda self: "plus")
    __neg__ = Counted(lambda self: "minus")
    __iadd__ = Counted(lambda self, other: "added")
    __call__ = Counted(lambda self, *values: values)
    __enter__ = Counted(lambda self: "entered")
    __exit__ = Counted(lambda self, *error: True)
    __iter__ = Counted(lambda self: iter("ab"))
    __bytes__ = Counted(lambda self: b"box")


class Plain:
    __len__ = Fixed()
    method = Fixed()


box = Box(1, 2, 3)
print(len(box), box + 4, box == 1, hash(box), box[7], 0 in box, bool(box), f"{box:x}", repr(box))
print(+box, -box, box(8, 9), bytes(box))
for item in box:
    print(item)
with box as entered:
    print(entered)
    raise KeyError("hidden")
print(Box.__dict__["__add__"].bound, Box.__dict__["__hash__"].bound, Box.__dict__["__pos__"].bound)
print(Box(*range(400)).size)
box += 1
print(box, len(Plain()), Plain().method(1, 2))
