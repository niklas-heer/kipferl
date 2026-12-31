# behaviour: builtins.vars.same-dict-as-globals-in-a-module
# behaviour: builtins.locals.same-dict-as-globals-in-a-module
# behaviour: builtins.globals.always-the-same-dict
# known-failure: globals() gives a view of the names that works like a dict but is a class of its own
# known-signature: the output matches, but the claimed symbol gives dict in CPython and object in Kipferl
# known-about: builtins.globals
# known-when: the program checks the type of that view, or uses a key that is not a string
import textwrap

print(vars() is globals(), locals() is globals(), globals() is globals())
print(vars(textwrap) is vars(textwrap))


def function(value):
    names = vars()
    print(names is globals(), sorted(names))
    return globals()


print(function(1) is globals())
vars()["added"] = 5
print(added, globals()["added"])
