# behaviour: builtins.classmethod.wraps-any-callable
class Box:
    def __init__(self, *items, **options):
        self.items = items
        self.options = options

    def show(self, *items):
        return type(self).__name__, items


class Recorder:
    def __call__(self, *items, **options):
        return items, options


class Owner:
    number = classmethod(int)
    box = classmethod(Box)
    text = classmethod(str)
    recorded = classmethod(Recorder())
    shown = classmethod(Box().show)
    size = staticmethod(len)
    plain = Recorder()
    kind = int


try:
    Owner.number()
except TypeError as error:
    print(type(error).__name__)
print(Owner.box(1, key=2).items, Owner().box(3).options, Owner.box(key=4).options)
print(Owner.text(), Owner().text())
print(Owner.recorded(1, key=2), Owner().recorded())
print(Owner.shown(1), Owner().shown())
print(Owner.size("abc"), Owner().plain(1), Owner().kind("7"))
print(Owner.box(*range(400)).items[398:], len(Owner.recorded(*range(400))[0]))
