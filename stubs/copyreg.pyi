"""Functions that tell copy and pickle how to take an object apart.

pickle() registers a function for a class of someone else. The function returns
what __reduce__() returns. copy and pickle look here before they ask the object.
"""

from typing import Any, Callable, Dict, Optional, Tuple, Union

_Reduce = Callable[[Any], Union[str, Tuple[Any, ...]]]

dispatch_table: Dict[type, _Reduce]

def pickle(ob_type: type, pickle_function: _Reduce, constructor_ob: Optional[Callable[..., Any]] = None) -> None: ...
def constructor(object: Callable[..., Any]) -> None: ...
def add_extension(module: str, name: str, code: int) -> None: ...
def remove_extension(module: str, name: str, code: int) -> None: ...
def clear_extension_cache() -> None: ...
