"""Escape codes for colors and styles.

Every function returns the code as text and prints nothing.
"""

from typing import Union

def reset() -> str:
    """
    End every color and style.
    """
    ...

def fg(color: Union[str, int]) -> str:
    """
    Set the text color: a name ("red", "bright_red"), a hex code ("#ff5500") or
    a number of the palette (0 to 255).
    """
    ...

def bg(color: Union[str, int]) -> str:
    """
    Set the background color. It takes the same values as fg().
    """
    ...

def rgb(r: int, g: int, b: int, bg: bool = False) -> str:
    """
    Set the text color, or the background with bg=True, from 0 to 255 each.
    Only the lowest 8 bits of a number count.
    """
    ...

def bold() -> str: ...
def dim() -> str: ...
def italic() -> str: ...
def underline() -> str: ...
def blink() -> str: ...
def reverse() -> str: ...
def hidden() -> str: ...
def strikethrough() -> str: ...
