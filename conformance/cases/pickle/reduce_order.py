# behaviour: pickle.dumps.asks-reduce-ex-before-reduce
# behaviour: pickle.dumps.gives-the-protocol-to-reduce-ex
# behaviour: pickle.dumps.uses-the-dispatch-table-first
import copyreg
import pickle

asked = []


class Plain:
    pass


class Both:
    def __reduce_ex__(self, protocol):
        asked.append(("reduce_ex", protocol))
        return Plain, (), {"by": "reduce_ex"}

    __reduce__ = "never asked"


class OnlyReduce:
    def __reduce__(self):
        asked.append("reduce")
        return Plain, (), {"by": "reduce"}


class CallsDefault:
    def __init__(self):
        self.x = 1

    def __reduce_ex__(self, protocol):
        asked.append("own")
        return super().__reduce_ex__(protocol)


class CallsDefaultReduce:
    def __init__(self):
        self.x = 1

    def __reduce__(self):
        asked.append("own")
        return super().__reduce__()


class Registered(Both):
    pass


class ChildOfRegistered(Registered):
    pass


copyreg.pickle(Registered, lambda value: (Plain, (), {"by": "table"}))

for kind in (Both, OnlyReduce, CallsDefault, CallsDefaultReduce, Registered, ChildOfRegistered):
    for protocol in range(6):
        result = pickle.loads(pickle.dumps(kind(), protocol))
        print(kind.__name__, protocol, type(result).__name__, result.__dict__, asked)
        asked.clear()
