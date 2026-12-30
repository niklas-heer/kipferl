# behaviour: builtins.set.methods-find-an-equal-frozenset
def outcome(action):
    try:
        return action()
    except (TypeError, KeyError) as error:
        print(type(error).__name__, error)
        return "stopped"


groups = set([frozenset([1]), frozenset([2]), 3])
print({1} in groups, {4} in groups, {1} in frozenset(groups))
print(groups.discard({1}), len(groups), groups.discard({9}), len(groups))
print(groups.remove({2}), groups)
print(outcome(lambda: groups.remove({5})))
print(outcome(lambda: groups.remove(5)))
print(outcome(lambda: groups.add({5})))
for action in [groups.add, groups.discard, groups.remove, groups.__contains__]:
    print(outcome(lambda: action([])))
print(outcome(lambda: groups.add()))
print(outcome(lambda: groups.add(1, 2)))
print(groups, len(groups))


class Named(set):
    def __hash__(self):
        return 7


name = Named([1])
print(name in {name}, len({name, name}))
