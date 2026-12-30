# behaviour: pickle.loads.skips-setstate-for-no-state
# behaviour: pickle.loads.sets-attributes-from-a-pair-of-dicts
# behaviour: pickle.dumps.writes-the-values-of-slots
import pickle


def state_class(name, answer):
    def get(self):
        return answer

    def set(self, state):
        self.given = state

    return type(name, (), {"__getstate__": get, "__setstate__": set})


Zero = state_class("Zero", 0)
No = state_class("No", False)
Nothing = state_class("Nothing", None)
Empty = state_class("Empty", {})
Text = state_class("Text", "text")


class Pair:
    def __getstate__(self):
        return {"x": 1}, {"y": 2}


class List:
    def __getstate__(self):
        return [1, 2]


class ListOfSlots:
    def __getstate__(self):
        return {"x": 1}, [1]


class Slots:
    __slots__ = ("a", "__hidden", "unset")

    def __init__(self):
        self.a = 1
        self.__hidden = [2]

    def show(self):
        return self.a, self.__hidden


class SlotsAndNames(Slots):
    def __init__(self):
        super().__init__()
        self.b = 3


for kind in (Zero, No, Nothing, Empty, Text, Pair):
    print(kind.__name__, [pickle.loads(pickle.dumps(kind(), protocol)).__dict__ for protocol in range(6)])

for kind in (List, ListOfSlots):
    try:
        pickle.loads(pickle.dumps(kind()))
    except pickle.UnpicklingError as error:
        print(kind.__name__, error)

for protocol in range(2, 6):
    print(protocol, pickle.loads(pickle.dumps(Slots(), protocol)).show(),
          pickle.loads(pickle.dumps(SlotsAndNames(), protocol)).b)
for protocol in range(2):
    try:
        pickle.dumps(Slots(), protocol)
    except TypeError as error:
        print(protocol, error)

print(object().__getstate__(), Slots().__getstate__(), SlotsAndNames().__getstate__())
print(SlotsAndNames().__reduce_ex__(4)[2:], object().__reduce_ex__(2)[1:])
