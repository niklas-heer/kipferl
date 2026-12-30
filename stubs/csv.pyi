"""Comma-separated text with lazy readers and minimal quoting.

reader is an iterator: it yields one row at a time, and list(reader(...))
collects them. A quoted field may span several lines. Other delimiters,
dialects and quoting modes are not supported.
Writer methods return the result of the supplied output object's write method.
"""

from typing import Any, Dict, Iterable, Iterator, List, Optional

QUOTE_MINIMAL: int
QUOTE_ALL: int
QUOTE_NONNUMERIC: int
QUOTE_NONE: int

class Error(Exception): ...

class reader:
    line_num: int
    def __init__(self, csvfile: Iterable[str]) -> None: ...
    def __iter__(self) -> Iterator[List[str]]: ...
    def __next__(self) -> List[str]: ...

class writer:
    def __init__(self, output: Any) -> None: ...
    def writerow(self, row: Iterable[Any]) -> Any: ...
    def writerows(self, rows: Iterable[Iterable[Any]]) -> None: ...

class DictReader:
    line_num: int
    fieldnames: Optional[List[str]]
    def __init__(
        self,
        data: Iterable[str],
        fieldnames: Optional[List[str]] = None,
        restkey: Optional[str] = None,
        restval: Any = None,
    ) -> None: ...
    def __iter__(self) -> Iterator[Dict[Any, Any]]: ...
    def __next__(self) -> Dict[Any, Any]: ...

class DictWriter:
    fieldnames: List[str]
    def __init__(
        self,
        output: Any,
        fieldnames: List[str],
        restval: Any = "",
        extrasaction: str = "raise",
    ) -> None: ...
    def writeheader(self) -> Any: ...
    def writerow(self, row: Dict[str, Any]) -> Any: ...
    def writerows(self, rows: Iterable[Dict[str, Any]]) -> None: ...
