# behaviour: builtins.bool.wrong-result-of-a-special-method
def show(function, *arguments):
    try:
        print(function(*arguments))
    except Exception as error:
        print(type(error).__name__, error)


class Sample:
    def __init__(self, result):
        self.result = result


class Length(Sample):
    def __len__(self):
        return self.result


class Truth(Sample):
    def __bool__(self):
        return self.result


class Hash(Sample):
    def __hash__(self):
        return self.result


class Iterable(Sample):
    def __iter__(self):
        return self.result


class Number:
    def __index__(self):
        return 4


def branch(value):
    if value:
        return "true"
    return "false"


for result in [0, 3, True, 2**32, -1, "x", None, 1.5, Number()]:
    sample = Length(result)
    show(len, sample)
    show(bool, sample)
    show(branch, sample)
    show(lambda value: not value, sample)
for result in [True, False, 1, None, "x"]:
    sample = Truth(result)
    show(bool, sample)
    show(branch, sample)
for result in [7, True, "x", None, 1.5]:
    show(hash, Hash(result))
for result in [5, None, [1]]:
    show(iter, Iterable(result))


class Fails:
    def __len__(self):
        return self.missing


show(len, Fails())
show(bool, Fails())


class Key:
    def __init__(self, name):
        self.name = name

    def __hash__(self):
        return 7


first, second = Key("first"), Key("second")
names = {first: 1, second: 2}
print(names[first], names[second], hash(first) == hash(second), Key("first") in names)
