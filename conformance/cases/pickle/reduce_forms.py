# behaviour: pickle.dumps.takes-every-form-of-reduce
# behaviour: pickle.loads.takes-every-form-of-reduce
# behaviour: pickle.dumps.checks-the-answer-of-reduce
import pickle


class Box:
    def __init__(self, *values):
        self.calls = [("init", values)]

    def extend(self, items):
        self.calls.append(("extend", list(items)))

    def __setitem__(self, key, value):
        self.calls.append((key, value))


class Answers:
    def __init__(self, *answer):
        self.answer = answer

    def __reduce__(self):
        return self.answer[0] if len(self.answer) == 1 else self.answer


def store(box, state):
    box.calls.append(("setter", state))


SHARED = Answers("SHARED")

forms = {
    "arguments": lambda: Answers(Box, (1, [2])),
    "state": lambda: Answers(Box, (1,), {"color": "red"}),
    "state None": lambda: Answers(Box, (), None),
    "one item": lambda: Answers(Box, (), None, iter([1])),
    "items": lambda: Answers(Box, (), None, iter([1, 2, 3])),
    "one pair": lambda: Answers(Box, (), None, None, iter([("a", 1)])),
    "pairs": lambda: Answers(Box, (), {"color": "red"}, iter([1, 2]), iter([("a", 1), ("b", 2)])),
    "setter": lambda: Answers(Box, (), {"color": "red"}, None, None, store),
    "setter without state": lambda: Answers(Box, (), None, None, None, store),
}
for name, make in forms.items():
    seen = []
    for protocol in range(6):
        result = pickle.loads(pickle.dumps(make(), protocol)).__dict__
        if result not in seen:
            seen.append(result)
    print(name, seen)

for protocol in range(6):
    print(protocol, pickle.loads(pickle.dumps(SHARED, protocol)) is SHARED)

for answer in [("MISSING",), (5,), (None,), ((Box,),), (Box, (), None, None, None, None, None), (5, ()), (Box, [1]),
               (Box, (), None, [1]), (Box, (), None, None, {1: 2}), (Box, (), 1, None, None, 5),
               (Box, (), None, None, iter([1]))]:
    try:
        pickle.dumps(Answers(*answer))
    except (pickle.PicklingError, TypeError) as error:
        print(type(error).__name__, str(error).split(" object at ")[0])
