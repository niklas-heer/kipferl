# behaviour: builtins.dict.fromkeys.has-a-name
# A native function has its own name, whatever variable holds it.
import math

get = dict.get
join = first = str.join
root = math.sqrt
print(first.__name__, first.__qualname__, get.__name__, get.__qualname__, get)
print(root.__name__, root.__qualname__, root.__module__, root)
print(dict.fromkeys.__name__, dict.fromkeys.__qualname__, bytes.fromhex.__name__, str.maketrans.__name__)
size = len
print(size.__name__, size.__module__, [].append.__name__, dict.fromkeys("ab"), math.sqrt(4))
