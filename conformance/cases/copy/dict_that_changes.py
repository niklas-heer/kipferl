# behaviour: copy.deepcopy.sees-a-hook-change-the-dict
# behaviour: copy.deepcopy.refuses-a-dict-that-changes-its-size
# behaviour: copy.deepcopy.copies-the-value-before-the-key
# behaviour: pickle.dumps.sees-a-hook-change-the-dict
# behaviour: pickle.dumps.refuses-a-dict-that-changes-its-size
import copy
import pickle


class Hook:
    def __deepcopy__(self, memo):
        act()
        return "copied"

    def __reduce__(self):
        act()
        return str, ("written",)


class Plain:
    pass


def names(*pairs):
    plain = Plain()
    for name, value in pairs:
        setattr(plain, name, value)
    return plain


def content(value):
    return value.__dict__ if type(value) is Plain else value


actions = {
    "replace": lambda target: target.update(b=2),
    "add": lambda target: target.update(c=3),
    "remove": lambda target: target.pop("b"),
    "nothing": lambda target: None,
}
copies = [("deepcopy", copy.deepcopy)]
for protocol in range(6):
    copies.append((protocol, lambda value, protocol=protocol: pickle.loads(pickle.dumps(value, protocol))))
for label, action in actions.items():
    for pairs in ([("a", Hook()), ("b", 1)], [("b", 1), ("a", Hook())], [("b", Hook())]):
        for name, make_copy in copies:
            for make in (lambda: dict(pairs), lambda: names(*pairs)):
                value = make()
                act = lambda: action(content(value))
                if label == "remove" and len(pairs) == 1:
                    continue
                try:
                    print(label, name, content(make_copy(value)))
                except RuntimeError as error:
                    print(label, name, error)


class Part:
    def __init__(self, name):
        self.name = name

    def __deepcopy__(self, memo):
        order.append(self.name)
        return self


class Table(dict):
    pass


for kind in (dict, Table):
    order = []
    copy.deepcopy(kind({Part("key 1"): Part("value 1"), Part("key 2"): Part("value 2")}))
    print(kind.__name__, order)
