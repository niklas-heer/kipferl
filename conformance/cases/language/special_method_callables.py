# behaviour: syntax.Call.special-methods-may-be-any-callable
class Recorder:
    def __call__(self, *items, **options):
        return items, options


class CallsObject:
    __call__ = Recorder()


class CallsType:
    __call__ = int


class CallsStatic:
    __call__ = staticmethod(lambda *items: items)


class CallsClass:
    __call__ = classmethod(lambda cls, *items: (cls.__name__, items))


class NewFromObject:
    __new__ = Recorder()


class InitFromStatic:
    @staticmethod
    def __init__(*items):
        print("init", items)


print(CallsObject()(4, key=5), CallsType()("6"), CallsStatic()(7), CallsClass()(8))
print(len(CallsObject()(*range(300))[0]), len(CallsStatic()(*range(300))), len(CallsClass()(*range(300))[1]))
print(NewFromObject(3)[0][1:])
print(type(InitFromStatic(1, 2)).__name__)
