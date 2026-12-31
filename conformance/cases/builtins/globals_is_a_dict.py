# behaviour: builtins.globals.is-a-dict
# known-failure: globals() gives a view of the names that works like a dict but is a class of its own
# known-signature: stdout line 1: expected 'dict True', got 'namedict True'
# known-about: builtins.globals
# known-when: the program compares the type of that view with dict
names = globals()
print(type(names).__name__, isinstance(names, dict))
names.update({"added": 1})
print(added, names.pop("added"), names.setdefault("other", 2), other)
