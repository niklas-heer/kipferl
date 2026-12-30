# behaviour: builtins.object.__setattr__.checks-its-arguments
# behaviour: builtins.object.__getattribute__.checks-its-arguments
# behaviour: builtins.object.__delattr__.checks-its-arguments
class Box:
    size = 1


box = Box()
object.__setattr__(box, "size", 2)
type.__setattr__(Box, "shared", 3)
box.__setattr__("own", 4)
print(box.size, Box.shared, box.__dict__, object.__getattribute__(box, "shared"))
object.__delattr__(box, "size")
type.__delattr__(Box, "shared")
box.__delattr__("own")
print(box.size, box.__dict__)
for action in (
    lambda: object.__setattr__(Box, "size", 1),
    lambda: object.__delattr__(Box, "size"),
    lambda: object.__setattr__(box, 1, 2),
    lambda: box.__delattr__("missing"),
    lambda: object.__getattribute__(box, "missing"),
    lambda: object.__setattr__(1, "size", 1),
    lambda: getattr(box, 1),
    lambda: setattr(box, 1, 2),
    lambda: delattr(box, 1),
):
    try:
        action()
    except (TypeError, AttributeError) as error:
        print(type(error).__name__, error)
