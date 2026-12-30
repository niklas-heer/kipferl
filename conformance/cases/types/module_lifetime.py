# behaviour: types.ModuleType.leaves-a-real-module-alone
# behaviour: types.ModuleType.stays-alive-while-something-needs-it
# behaviour: builtins.exec.keeps-its-module-alive
# behaviour: sys.modules.keeps-the-real-module-beside-a-made-one
# timeout: 30
import json
import sys
from types import ModuleType


def make(name):
    module = ModuleType(name)
    module.value = [name] * 3
    module.me = module
    return module


for index in range(20000):
    module = make("json")
del module
print(json.dumps([1]), sys.modules["json"] is json, json.__name__)

names = make("kept").__dict__
functions = []
for index in range(50):
    module = make("m" + str(index))
    exec("def read():\n    return __name__, value, me.value is value", module.__dict__)
    functions.append(module.read)
del module
rest = [make("other") for index in range(20000)]
print(names["__name__"], names["value"])
print(functions[0](), functions[49]())
