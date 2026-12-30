# behaviour: inspect.signature.gives-what-cpython-can-read-from-a-pickle
# behaviour: inspect.Parameter.has-the-state-of-cpython-in-a-pickle
import copy
import inspect
import pickle


def function(x: int = 1, /, *args, y=2) -> str:
    return str(x)


function()
signature = inspect.signature(function)
for parameter in signature.parameters.values():
    print(parameter.__reduce__())
    for protocol in range(6):
        print(pickle.loads(pickle.dumps(parameter, protocol)) == parameter)
print(signature.__reduce__())
print([pickle.loads(pickle.dumps(signature, protocol)) for protocol in range(6)])
print(copy.copy(signature), copy.deepcopy(signature) == signature)
print(pickle.loads(pickle.dumps(inspect.Parameter.empty)) is inspect.Parameter.empty)
