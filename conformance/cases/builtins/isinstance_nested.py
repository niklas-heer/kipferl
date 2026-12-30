# behaviour: builtins.isinstance.nested-tuples-of-classes
def outcome(action):
    try:
        return action()
    except (TypeError, RecursionError) as error:
        print(type(error).__name__, error)
        return "stopped"


print(isinstance(1, (str, (float, (int,)))), isinstance(1, (str, (float, ()))))
print(outcome(lambda: isinstance(1, 5)))
print(outcome(lambda: isinstance(1, (str, 5))))
print(outcome(lambda: isinstance(1, (int, 5))))
print(outcome(lambda: isinstance(1, (str, [int]))))

classes = (int,)
for _ in range(9900):
    classes = (classes,)
print(isinstance(1, classes), isinstance("a", classes))
for _ in range(200):
    classes = (classes,)
print(outcome(lambda: isinstance(1, classes)))
