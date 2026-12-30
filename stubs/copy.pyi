"""Shallow and recursive copies.

Both functions ask an object in the order of CPython 3.12: __copy__ or
__deepcopy__, copyreg.dispatch_table, then __reduce_ex__(4). So __getstate__,
__setstate__, __reduce__ and __getnewargs__ decide what a copy contains. Deep
copies keep shared references and cycles. Generators, modules and open files
raise TypeError.
"""

from typing import Any

class Error(Exception): ...

error = Error

def copy(x: Any) -> Any: ...
def deepcopy(x: Any, memo: Any = None) -> Any: ...
