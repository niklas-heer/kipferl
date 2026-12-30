# behaviour: syntax.YieldFrom.gives-the-first-argument-of-stopiteration
class Stops:
    def __init__(self, *arguments):
        self.arguments = arguments
        self.started = False

    def __iter__(self):
        return self

    def __next__(self):
        if self.started:
            raise StopIteration(*self.arguments)
        self.started = True
        return "item"

    def send(self, value):
        raise StopIteration(*self.arguments)

    def throw(self, *error):
        raise StopIteration(*self.arguments)


def delegate(iterator):
    result = yield from iterator
    print("result", result)


for arguments in ((), (1,), (1, 2), ((1, 2),), (None,), ([], 3)):
    list(delegate(Stops(*arguments)))
    for resume in (lambda generator: generator.send(1), lambda generator: generator.throw(ValueError("x"))):
        generator = delegate(Stops(*arguments))
        next(generator)
        try:
            resume(generator)
        except StopIteration as stop:
            print("stopped", stop.value)
    stop = StopIteration(*arguments)
    print(stop.value, stop.args)
