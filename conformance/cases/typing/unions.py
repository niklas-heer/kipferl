# behaviour: typing.Union.members-and-text
# behaviour: typing.Optional.members-and-text
# behaviour: typing.get_args.unions-and-literals
# behaviour: typing.get_origin.unions-and-literals
import typing
from typing import Annotated, Any, Literal, Optional, TypeVar, Union


class Shape:
    pass


T = TypeVar("T")
print(Union[int, str], Union[int, None], Optional[Shape], Union[int, str, None], Union[int], Union[int, Union[str, int]])
print(Union[int, str] == (str | int), Union[int, str] | None, float | Optional[int], Union["Shape", int], Optional["Shape"])
print(T | None, int | T, Any | None, Optional[Any], Literal["a"] | None, Annotated[int, "unit"])
print(typing.get_args(int | str), typing.get_args(Optional[int]), typing.get_args(int), typing.get_args(Literal["a", 1]), typing.get_args(Annotated[int, 5]))
print(typing.get_origin(int | str), typing.get_origin(Optional[int]), typing.get_origin(int), typing.get_origin(Literal["a"]))
for action in (lambda: Union[()], lambda: Optional[int, str]):
    try:
        print(action())
    except TypeError as error:
        print(type(error).__name__, error)
