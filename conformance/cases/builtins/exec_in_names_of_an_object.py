# behaviour: builtins.exec.uses-the-names-of-any-object
# behaviour: builtins.eval.uses-the-names-of-any-object
from types import ModuleType

CODE = """
total = start + 1


class Made:
    pass


def change():
    global total
    total += 1
    return total
"""


class Holder:
    pass


holder = Holder()
holder.start = 5
module = ModuleType("made")
module.start = 7
for target in (holder, module):
    exec(CODE, target.__dict__)
    print(target.total, target.change(), target.total)
print(module.Made.__module__, module.change.__module__, eval("total + 1", module.__dict__))
try:
    exec("x = 1", Holder.__dict__)
except TypeError as error:
    print(error)
