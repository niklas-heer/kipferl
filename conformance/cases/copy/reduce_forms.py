# behaviour: copy.copy.takes-every-form-of-reduce
# behaviour: copy.deepcopy.takes-every-form-of-reduce
import copy


class Box:
    def __init__(self, *values):
        self.calls = [("init", values)]

    def append(self, item):
        self.calls.append(("append", item))

    def __setitem__(self, key, value):
        self.calls.append((key, value))


class Answers:
    def __init__(self, *answer):
        self.answer = answer

    def __reduce__(self):
        return self.answer[0] if len(self.answer) == 1 else self.answer


inner = [1]
forms = {
    "arguments": lambda: Answers(Box, (inner,)),
    "state": lambda: Answers(Box, (), {"color": inner}),
    "items": lambda: Answers(Box, (), None, iter([inner, 2])),
    "pairs": lambda: Answers(Box, (), {"color": inner}, None, iter([("a", inner)])),
    "two dicts": lambda: Answers(Box, (), ({"x": inner}, {"y": inner})),
}
for name, make in forms.items():
    shallow, deep = copy.copy(make()).__dict__, copy.deepcopy(make()).__dict__
    print(name, shallow, deep == shallow)
    shared = [value for value in list(shallow.values()) if value is inner]
    print(name, len(shared), [value is inner for value in deep.values()])

named = Answers("anything")
print(copy.copy(named) is named, copy.deepcopy(named) is named)

for answer in [(5,), (None,), ((Box,),), (Box, (), None, None, None, None, None), (5, ()),
               (Box, (), None, None, iter([1])), (Box, (), [1, 2]), (Box, (), ({}, [1]))]:
    for make in (copy.copy, copy.deepcopy):
        try:
            make(Answers(*answer))
        except (TypeError, AttributeError) as error:
            print(type(error).__name__, error)
