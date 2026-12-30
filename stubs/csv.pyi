"""Read and write comma-separated text, like CPython 3.12.

reader is an iterator: it yields one row at a time, and list(reader(...))
collects them. A quoted field may span several lines. Every option of a dialect
is also a keyword of reader, writer, DictReader and DictWriter: delimiter,
quotechar, escapechar, lineterminator, quoting, doublequote, skipinitialspace
and strict. Writer methods return the result of the write method of the output.
"""

from typing import Any, Dict, Iterable, Iterator, List, Optional, Sequence, Type, Union

QUOTE_MINIMAL: int
QUOTE_ALL: int
QUOTE_NONNUMERIC: int
QUOTE_NONE: int
QUOTE_STRINGS: int
QUOTE_NOTNULL: int

class Error(Exception): ...

class Dialect:
    delimiter: str
    quotechar: Optional[str]
    escapechar: Optional[str]
    doublequote: bool
    skipinitialspace: bool
    lineterminator: str
    quoting: int
    def __init__(self) -> None: ...

class excel(Dialect): ...
class excel_tab(excel): ...
class unix_dialect(Dialect): ...

_Dialect = Union[str, Dialect, Type[Dialect], None]

class reader:
    dialect: Any
    line_num: int
    def __init__(
        self,
        iterable: Iterable[str],
        dialect: _Dialect = None,
        *,
        delimiter: str = ",",
        quotechar: Optional[str] = '"',
        escapechar: Optional[str] = None,
        doublequote: bool = True,
        skipinitialspace: bool = False,
        lineterminator: str = "\r\n",
        quoting: int = 0,
        strict: bool = False,
    ) -> None: ...
    def __iter__(self) -> Iterator[List[Any]]: ...
    def __next__(self) -> List[Any]: ...

class writer:
    dialect: Any
    def __init__(
        self,
        fileobj: Any,
        dialect: _Dialect = None,
        *,
        delimiter: str = ",",
        quotechar: Optional[str] = '"',
        escapechar: Optional[str] = None,
        doublequote: bool = True,
        skipinitialspace: bool = False,
        lineterminator: str = "\r\n",
        quoting: int = 0,
        strict: bool = False,
    ) -> None: ...
    def writerow(self, row: Iterable[Any]) -> Any: ...
    def writerows(self, rows: Iterable[Iterable[Any]]) -> None: ...

class DictReader:
    line_num: int
    fieldnames: Optional[Sequence[str]]
    restkey: Any
    restval: Any
    reader: Any
    def __init__(
        self,
        f: Iterable[str],
        fieldnames: Optional[Iterable[str]] = None,
        restkey: Any = None,
        restval: Any = None,
        dialect: _Dialect = "excel",
        **kwds: Any,
    ) -> None: ...
    def __iter__(self) -> Iterator[Dict[Any, Any]]: ...
    def __next__(self) -> Dict[Any, Any]: ...

class DictWriter:
    fieldnames: Sequence[str]
    restval: Any
    extrasaction: str
    writer: Any
    def __init__(
        self,
        f: Any,
        fieldnames: Iterable[str],
        restval: Any = "",
        extrasaction: str = "raise",
        dialect: _Dialect = "excel",
        **kwds: Any,
    ) -> None: ...
    def writeheader(self) -> Any: ...
    def writerow(self, rowdict: Dict[str, Any]) -> Any: ...
    def writerows(self, rowdicts: Iterable[Dict[str, Any]]) -> None: ...

class Sniffer:
    preferred: List[str]
    def __init__(self) -> None: ...
    def sniff(self, sample: str, delimiters: Optional[str] = None) -> Type[Dialect]: ...
    def has_header(self, sample: str) -> bool: ...

def register_dialect(name: str, dialect: _Dialect = None, **options: Any) -> None: ...
def unregister_dialect(name: str) -> None: ...
def get_dialect(name: str) -> Any: ...
def list_dialects() -> List[str]: ...
def field_size_limit(new: Optional[int] = None) -> int: ...
