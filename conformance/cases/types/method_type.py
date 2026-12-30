# behaviour: types.MethodType.binds-any-callable-to-an-object
import types


class Box:
    def show(self, *items):
        return type(self).__name__, items


class Recorder:
    def __call__(self, *items, **options):
        return items, options


bound = types.MethodType(Box().show, 9)
print(bound(1), bound.__self__, bound.__func__(2))
print(types.MethodType(Recorder(), 9)(1, key=2), types.MethodType(int, "12")(), types.MethodType(len, "abc")())
print(types.MethodType(lambda *items: items, "a")(*range(300))[298:])
for values in ((1, 2), (len, None), (len,), ()):
    try:
        types.MethodType(*values)
    except TypeError as error:
        print(type(error).__name__, error)
box = Box()
box.show = types.MethodType(lambda self, item: (self is box, item), box)
print(getattr(box, "show")(5))
