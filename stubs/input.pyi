"""Questions that the user answers in the terminal.

The user cancels with Escape or Ctrl+C.
"""

from typing import Any, List, Optional, Sequence, TypeVar, Union

T = TypeVar("T")

def confirm(prompt: str, default: bool = True) -> bool:
    """
    Ask a yes or no question. Enter gives the default, cancelling gives False.
    """
    ...

def select(
    prompt: str, choices: Sequence[T], default: Union[int, str] = 0
) -> Optional[T]:
    """
    Let the user pick one choice. Cancelling gives None. Without choices there is
    no question: the result is None, and the default does not matter.

    Args:
        prompt: The question
        choices: What the user can pick
        default: Index (from 0) or text of the choice to start at
    """
    ...

def multiselect(
    prompt: str,
    choices: Sequence[T],
    defaults: Optional[Sequence[Union[int, str]]] = None,
) -> List[T]:
    """
    Let the user pick any number of choices. Cancelling gives an empty list.
    Without choices there is no question: the result is an empty list, and the
    defaults do not matter.

    Args:
        prompt: The question
        choices: What the user can pick
        defaults: Indexes (from 0) or texts of the choices that are on at the start
    """
    ...

def prompt(message: str, default: Any = None) -> str:
    """
    Ask for a line of text. Cancelling gives the default, or "" without one.
    The default can be any value, and the result is its text.
    """
    ...

def password(message: str) -> str:
    """
    Ask for a line of text that stays hidden. Cancelling gives "".
    """
    ...
