# behaviour: pickle.dumps.asks-for-the-arguments-of-new
# behaviour: pickle.loads.gives-the-arguments-to-new
import pickle


class Positional:
    def __new__(cls, a, b=2):
        self = object.__new__(cls)
        self.given = a, b
        return self

    def __getnewargs__(self):
        return self.given


class Named:
    def __new__(cls, a, *, b=2):
        self = object.__new__(cls)
        self.given = a, b
        return self

    def __getnewargs_ex__(self):
        return self.given[:1], {"b": self.given[1]}

    __getnewargs__ = "__getnewargs_ex__ comes first"


class Needs:
    def __new__(cls, a):
        return object.__new__(cls)


def wrong(name, answer):
    return type(name, (), {name: lambda self: answer})()


for protocol in range(2, 6):
    for value in (Positional(1, 5), Named(1, b=5)):
        print(protocol, type(value).__name__, pickle.loads(pickle.dumps(value, protocol)).given)

for value in (wrong("__getnewargs__", [1]), wrong("__getnewargs_ex__", [1]), wrong("__getnewargs_ex__", (1, 2, 3)),
              wrong("__getnewargs_ex__", ([1], {})), wrong("__getnewargs_ex__", ((1,), []))):
    try:
        pickle.dumps(value)
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)

data = pickle.dumps(Needs(1))
try:
    pickle.loads(data)
except TypeError as error:
    print(type(error).__name__)
