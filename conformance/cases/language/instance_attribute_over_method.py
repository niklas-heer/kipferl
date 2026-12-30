# behaviour: syntax.Attribute.instance-attribute-hides-a-method-of-the-class
import types


class Recorder:
    def __call__(self, *items):
        return "object", items


class Base:
    def inherited(self, *items):
        return "base", items


class Service(Base):
    def load(self, *items):
        return "method", items

    @staticmethod
    def static(*items):
        return "static", items

    @classmethod
    def shared(cls, *items):
        return "class", cls.__name__, items

    @property
    def computed(self):
        return lambda *items: ("property", items)

    def run(self):
        return self.load(1), self.static(2), self.shared(3), self.inherited(4), self.computed(5)

    def above(self):
        return super().inherited(6)

    def __len__(self):
        return 3


def replace(value):
    service = Service()
    for name in ("load", "static", "shared", "inherited", "computed", "__len__"):
        service.__dict__[name] = value
    return service


values = {
    "function": lambda *items: ("function", items),
    "bound method": Service().load,
    "class": str,
    "object": Recorder(),
    "new method": types.MethodType(lambda *items: len(items), None or "receiver"),
}
print(Service().run())
for kind, value in values.items():
    service = replace(value)
    print(kind, service.run(), service.above(), service.load(*[7], **{}), len(service))
for value in (5, None, "text"):
    service = replace(value)
    for call in (lambda: service.load(1), lambda: service.static(), lambda: service.inherited(*[1])):
        try:
            call()
        except TypeError as error:
            print(type(error).__name__, error)
    print(service.computed(8), service.above(), len(service))

service = Service()
service.load = lambda: "replaced"
print(service.load())
del service.load
print(service.load())
Service.late = lambda self, item: ("late", item)
print(service.late(1), Service.late(service, 2), Service.load(service, 3), Service.shared(4), Service.static(5))
types.extra = lambda *items: ("module", items)
print(types.extra(6))
