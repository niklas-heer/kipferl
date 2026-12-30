# behaviour: builtins.object.__getattribute__.proxy-passes-everything-on
class Target:
    def describe(self):
        return type(self).__name__, self.size


class Proxy:
    def __init__(self, target):
        object.__setattr__(self, "_target", target)

    def __getattribute__(self, name):
        return getattr(object.__getattribute__(self, "_target"), name)

    def __setattr__(self, name, value):
        setattr(object.__getattribute__(self, "_target"), name, value)

    def __delattr__(self, name):
        delattr(object.__getattribute__(self, "_target"), name)


target = Target()
proxy = Proxy(target)
proxy.size = 4
print(proxy.size, proxy.describe(), target.__dict__, proxy.__class__.__name__, type(proxy).__name__)
del proxy.size
print(target.__dict__)
