"""Control of the terminal: size, keys, cursor and screen."""

from typing import Optional, Tuple

def size() -> Tuple[int, int]:
    """
    Return columns and rows, or (80, 24) without a terminal.
    """
    ...

def raw_mode(enabled: bool) -> None:
    """
    Give keys to read_key() at once and without showing them.
    """
    ...

def read_key() -> Optional[str]:
    """
    Return the next key: a character, or a name such as "up" or "enter".

    In raw mode this waits a tenth of a second and returns None if no key came.
    None also stands for the end of the input.
    """
    ...

def cursor_pos(x: int, y: int) -> None:
    """
    Move the cursor to a column and a row. The top left corner is (0, 0).
    """
    ...

def cursor_up(n: int = 1) -> None: ...
def cursor_down(n: int = 1) -> None: ...
def cursor_left(n: int = 1) -> None: ...
def cursor_right(n: int = 1) -> None: ...
def clear() -> None:
    """
    Clear the screen and move the cursor to its top left corner.
    """
    ...

def clear_line() -> None:
    """
    Clear the line and move the cursor to its start.
    """
    ...

def hide_cursor() -> None: ...
def show_cursor() -> None: ...
def is_tty() -> bool:
    """
    Tell whether the standard output is a terminal.
    """
    ...

def write(text: str) -> None:
    """
    Write text to the standard output at once, without a line end.
    """
    ...
