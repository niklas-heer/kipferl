# behaviour: operator.length_hint.checks-the-answers
import operator


class Answer:
    def __init__(self, answer):
        self.answer = answer

    def __length_hint__(self):
        if isinstance(self.answer, type):
            raise self.answer("no hint")
        return self.answer


class BrokenLength(Answer):
    def __len__(self):
        raise TypeError("no length")


class Failing:
    def __len__(self):
        raise RuntimeError("broken")


values = [Answer(4), Answer(True), Answer(-1), Answer("4"), Answer(None), Answer(NotImplemented)]
values += [Answer(TypeError), Answer(KeyError), BrokenLength(5), Failing(), 1, None]
for value in values:
    for default in (0, 3, True, -2, "x", None, 1.0):
        try:
            print(repr(operator.length_hint(value, default)))
        except Exception as error:
            print(type(error).__name__, error)
