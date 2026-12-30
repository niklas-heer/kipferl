# behaviour: syntax.Subscript.names-of-a-class-cannot-be-changed
class Box:
    size = 1


def store():
    Box.__dict__["size"] = 2


def remove():
    del Box.__dict__["size"]


for change in (store, remove, lambda: Box.__dict__.pop("size"), lambda: Box.__dict__.update(size=3), lambda: Box.__dict__.setdefault("size", 4)):
    try:
        change()
    except (TypeError, AttributeError) as error:
        print(type(error).__name__, error)
print(Box.size, Box.__dict__["size"])
