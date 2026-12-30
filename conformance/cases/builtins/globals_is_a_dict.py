# behaviour: builtins.globals.is-a-dict
# known-failure: globals() gives a namedict, which is no dict and lacks update, pop and setdefault
# known-signature: AttributeError: 'namedict' object has no attribute 'update'
# known-about: builtins.globals
names = globals()
print(type(names).__name__, isinstance(names, dict))
names.update({"added": 1})
print(added, names.pop("added"), names.setdefault("other", 2), other)
