# behaviour: inspect.Parameter.default-and-annotation
from inspect import Parameter

NORMAL = Parameter.POSITIONAL_OR_KEYWORD
for parameter in (
    Parameter("a", NORMAL),
    Parameter("a", NORMAL, default=3),
    Parameter("a", NORMAL, default=None),
    Parameter("a", NORMAL, annotation=int),
    Parameter("a", NORMAL, annotation="int", default="x"),
    Parameter(name="rest", kind=Parameter.VAR_POSITIONAL, annotation=Parameter),
    Parameter("more", Parameter.VAR_KEYWORD),
):
    print(parameter, repr(parameter), repr(parameter.kind), parameter.kind, parameter.kind.description)
    print(parameter.name, parameter.default is Parameter.empty, parameter.annotation is Parameter.empty)

first = Parameter("a", NORMAL, default=1)
print(first == Parameter("a", NORMAL, default=1), first == Parameter("a", NORMAL), first == 1)
print(hash(first) == hash(Parameter("a", NORMAL, default=1)))
print(first.replace(name="b", annotation=str), first.replace(default=Parameter.empty, kind=Parameter.KEYWORD_ONLY))
for call in (
    lambda: Parameter("a", Parameter.VAR_POSITIONAL, default=1),
    lambda: Parameter("a", Parameter.VAR_KEYWORD, default=1),
    lambda: Parameter("1", NORMAL),
    lambda: Parameter("class", NORMAL),
    lambda: Parameter(3, NORMAL),
    lambda: Parameter("a", 9),
):
    try:
        print(call())
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
