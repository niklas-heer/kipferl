"""Pathname patterns, as in CPython. Results come in the order of the directory.

dir_fd raises NotImplementedError.
"""

from collections.abc import Iterator
from os import PathLike
from typing import AnyStr, Optional, Union

def escape(pathname: AnyStr) -> AnyStr: ...
def glob(pathname: AnyStr, *, root_dir: Optional[Union[str, bytes, PathLike]] = None, dir_fd: Optional[int] = None,
         recursive: bool = False, include_hidden: bool = False) -> list[AnyStr]: ...
def iglob(pathname: AnyStr, *, root_dir: Optional[Union[str, bytes, PathLike]] = None, dir_fd: Optional[int] = None,
          recursive: bool = False, include_hidden: bool = False) -> Iterator[AnyStr]: ...
def has_magic(s: Union[str, bytes]) -> bool: ...
