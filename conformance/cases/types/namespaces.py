# behaviour: types.SimpleNamespace.holds-attributes
from types import FunctionType, MappingProxyType, ModuleType, SimpleNamespace
import sys

class Named:
    def method(self):
        return 1


print(Named().method(), type(Named.method) is FunctionType)
space = SimpleNamespace(alpha=1, beta="b")
space.gamma = [3]
print(space.alpha, space.beta, space == SimpleNamespace(alpha=1, beta="b", gamma=[3]), space == 5)
print(SimpleNamespace(x=1), SimpleNamespace(), repr(SimpleNamespace(a="q")))
view = MappingProxyType({"a": 1})
print(view["a"], len(view), list(view), view.get("b"), dict(view), view, "a" in view)
try:
    view["b"] = 2
except TypeError as error:
    print(error)
print(isinstance(Named().method, FunctionType), isinstance(sys, ModuleType))
