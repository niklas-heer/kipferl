# behaviour: builtins.type.can-be-replaced-with-a-metaclass
# known-failure: metaclasses are not supported
# known-signature: TypeError: Kipferl does not support metaclasses yet ('Collected' uses a 'function' object)
# known-about: syntax.ClassDef
def collect(name, bases, namespace):
    return name, bases, namespace["value"]


class Plain(metaclass=type):
    pass


print(Plain.__name__, type(Plain).__name__)


class Collected(metaclass=collect):
    value = 3


print(Collected)
