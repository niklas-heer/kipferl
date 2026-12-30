# behaviour: inspect.Signature.shows-what-it-is-given
from inspect import Parameter, Signature

NORMAL = Parameter.POSITIONAL_OR_KEYWORD
a = Parameter("a", NORMAL)
b = Parameter("b", NORMAL, default=1)
key = Parameter("key", Parameter.KEYWORD_ONLY)
only = Parameter("only", Parameter.POSITIONAL_ONLY)
for signature in (
    Signature(),
    Signature(return_annotation=int),
    Signature(return_annotation=None),
    Signature([a, b]),
    Signature(parameters=[only, a, key], return_annotation="str"),
    Signature([only]),
    Signature([only, Parameter("rest", Parameter.VAR_POSITIONAL), key]),
):
    print(signature, repr(signature), list(signature.parameters), signature.return_annotation is Signature.empty)
print(Signature() == Signature(), Signature([a]) == Signature([b]), Signature([a]) == Signature([a], return_annotation=int))
print(hash(Signature([a, key])) == hash(Signature([a, key])), Signature() == 1)
print(Signature([a], return_annotation=int).replace(return_annotation=Signature.empty), Signature([a]).replace(parameters=[b]))
for parameters in [a, a], [b, a], [key, a], [a, only]:
    try:
        Signature(parameters)
    except ValueError as error:
        print(error)
try:
    Signature([a]).parameters["x"] = b
except TypeError as error:
    print(error)
