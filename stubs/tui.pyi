"""Boxes, tables, rules, messages and progress for people.

Text can hold escape codes, wide characters and several lines. In a terminal,
boxes, tables, rules and progress lines stay within its width. A color is a name
such as "red" or "bright_red", or a hex code such as "#ff5500".
"""

from typing import Any, Optional, Sequence, Union

BORDER_ROUNDED: int
BORDER_SQUARE: int
BORDER_DOUBLE: int
BORDER_HEAVY: int
BORDER_NONE: int
ALIGN_LEFT: int
ALIGN_RIGHT: int
ALIGN_CENTER: int

def style(
    text: str,
    fg: Optional[str] = None,
    bg: Optional[str] = None,
    bold: bool = False,
    dim: bool = False,
    italic: bool = False,
    underline: bool = False,
    strikethrough: bool = False,
) -> str:
    """
    Return the text with a style. Nothing is printed.
    """
    ...

def box(
    content: str,
    title: Optional[str] = None,
    border: Union[str, int] = "rounded",
    border_color: Optional[str] = None,
    padding: int = 1,
) -> None:
    """
    Print text in a box.

    Args:
        content: The text, which can have several lines
        title: Text in the top border
        border: "rounded", "square", "double", "heavy" or "none"
        border_color: Color of the border
        padding: Spaces to the left and right of the text

    Example:
        box("Deploying", title="Release", border="rounded")
    """
    ...

def rule(
    title: Optional[str] = None,
    char: Optional[str] = "─",
    color: Optional[str] = None,
    width: Optional[int] = None,
    align: int = 2,
) -> None:
    """
    Print a horizontal line, with a title in it if there is one.

    Args:
        title: Text in the line
        char: What the line is made of
        color: Color of the line
        width: Columns of the line, 80 by default
        align: ALIGN_LEFT, ALIGN_CENTER or ALIGN_RIGHT. The title is in the
            middle by default
    """
    ...

def progress(
    current: int,
    total: int,
    label: Optional[str] = None,
    width: int = 40,
    color: Optional[str] = None,
    elapsed: Union[float, str, None] = None,
) -> None:
    """
    Draw a progress bar over the current line. Call progress_done() at the end.

    Args:
        current: How much is done
        total: How much there is to do
        label: Text before the bar
        width: Columns of the bar
        color: Color of the bar
        elapsed: Seconds to show behind the percentage, or your own text
    """
    ...

def progress_done() -> None:
    """
    End the line of progress() or spinner().
    """
    ...

def visible_len(text: Any) -> int:
    """
    Count the columns that text takes in a terminal. Escape codes take none.
    """
    ...

def success(message: Any) -> None:
    """
    Print a message behind a green check mark.
    """
    ...

def error(message: Any) -> None:
    """
    Print a message behind a red cross. It goes to the standard output.
    """
    ...

def warning(message: Any) -> None:
    """
    Print a message behind a yellow warning sign.
    """
    ...

def info(message: Any) -> None:
    """
    Print a message behind a blue info sign.
    """
    ...

def spinner_frame(index: int) -> str:
    """
    Return one of the 10 spinner characters. The index can go on forever.
    """
    ...

def spinner(
    frame: int,
    message: Optional[str] = None,
    color: Optional[str] = None,
) -> None:
    """
    Draw a spinner over the current line. Call progress_done() at the end.

    Args:
        frame: Number of the frame, one more with every call
        message: Text behind the spinner
        color: Color of the spinner
    """
    ...

def table(
    rows: Sequence[Sequence[Any]],
    headers: bool = False,
    border: Union[str, int] = "square",
    border_color: Optional[str] = None,
) -> None:
    """
    Print rows as a table. In a narrow terminal, long cells wrap. In a very
    narrow one they are cut and end with "…".

    Args:
        rows: Lists or tuples of cells. A cell can be any value, None is empty
        headers: Whether the first row holds the names of the columns
        border: "square", "rounded", "double", "heavy" or "none"
        border_color: Color of the border

    Example:
        table([["Name", "Age"], ["Alice", 25]], headers=True)
    """
    ...
