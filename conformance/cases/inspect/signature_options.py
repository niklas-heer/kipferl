# behaviour: inspect.signature.wrapped-functions-and-text-annotations
import functools
import inspect


def scale(shape, factor: "int" = 2, *rest: int, unit: str, name: "str | None" = None, **more) -> "float": ...


print(scale(1, unit="m"), inspect.signature(scale))
print(inspect.signature(obj=scale, eval_str=True))
print(inspect.signature(scale, eval_str=True, globals={"int": bytes, "str": str, "float": 4}))
print(inspect.signature(scale, eval_str=True, locals={"int": bytes}))
print(inspect.signature(scale, globals={}, locals={}))


@functools.wraps(scale)
def wrapper(*args, **kwargs): ...


print(wrapper(), inspect.signature(wrapper))
print(inspect.signature(wrapper, follow_wrapped=True) == inspect.signature(scale))
print(inspect.signature(wrapper, follow_wrapped=False))


def unknown(value: "missing"): ...


try:
    inspect.signature(unknown, eval_str=True)
except NameError as error:
    print(type(error).__name__, error)
print(unknown(1), inspect.signature(unknown))
print(inspect.get_annotations(unknown), inspect.get_annotations(scale, eval_str=True))
