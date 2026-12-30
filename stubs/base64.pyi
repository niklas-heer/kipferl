"""
base64 - Native module
"""

from typing import Optional, Any, List, Callable, TypeVar, Iterable, Iterator

def b64encode(s: Any, altchars: Any = None) -> bytes:
    ...

def b64decode(s: Any, altchars: Any = None, validate: bool = False) -> bytes:
    ...

def urlsafe_b64encode(s: Any) -> bytes:
    ...

def urlsafe_b64decode(s: Any) -> bytes:
    ...

def encodebytes(value: Any) -> bytes:
    """
    For simplicity, this just calls b64encode without newlines
    """
    ...

def decodebytes(value: Any) -> bytes:
    ...
