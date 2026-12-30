# behaviour: traceback.format_exc.shows-the-notes-after-the-message
import traceback


class Bad:
    def __str__(self):
        raise ValueError("no text")


def show(notes):
    error = KeyError("k")
    error.__notes__ = notes
    try:
        raise error
    except KeyError as raised:
        print(type(raised).__name__, raised.args)
        text = traceback.format_exc()
        print(text[text.index("KeyError"):].rstrip("\n"))


for notes in (["one", "two\nthree"], [], ["", 5, Bad(), "last"], "text", 5, ("a", "b")):
    show(notes)
