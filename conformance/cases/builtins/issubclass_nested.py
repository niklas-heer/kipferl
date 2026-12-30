# behaviour: builtins.issubclass.tuples-of-classes
def outcome(action):
    try:
        return action()
    except (TypeError, RecursionError) as error:
        print(type(error).__name__, error)
        return "stopped"


print(issubclass(bool, (str, int)), issubclass(bool, (str, (float, (int,)))))
print(issubclass(bool, ()), issubclass(bool, (str, float)))
print(outcome(lambda: issubclass(1, int)))
print(outcome(lambda: issubclass(int, 1)))
print(outcome(lambda: issubclass(int, (str, 1))))

classes = (int,)
for _ in range(10100):
    classes = (classes,)
print(outcome(lambda: issubclass(int, classes)))
