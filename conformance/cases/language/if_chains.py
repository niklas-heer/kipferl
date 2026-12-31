# behaviour: syntax.If.takes-the-first-true-branch-only
# behaviour: syntax.If.asks-the-truth-of-any-object
# behaviour: syntax.IfExp.evaluates-one-side-only
def check(name, answer):
    print("ask", name)
    return answer


def pick(value):
    if check("first", value > 10):
        return "large"
    elif check("second", value > 5):
        return "middle"
    elif check("third", value > 0):
        return "small"
    else:
        return "none"


for number in (20, 7, 1, -1):
    print(number, pick(number))


class Box:
    def __init__(self, size):
        self.size = size

    def __len__(self):
        return self.size


class Broken:
    def __bool__(self):
        return 2


def branch(value):
    if value:
        return "true"
    return "false"


for value in (0, 0.0, "", "0", [], [0], {}, None, Box(0), Box(2), (), ((),), -1, b"", range(0)):
    print(type(value).__name__, branch(value))
try:
    branch(Broken())
except TypeError as error:
    print(type(error).__name__, error)
for one, two in ((True, []), ([], "yes"), (0, None)):
    print(check("left", "a") if check("condition", one) else check("middle", "b") if check("other", two) else check("right", "c"))
