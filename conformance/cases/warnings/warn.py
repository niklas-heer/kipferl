# behaviour: warnings.warn.writes-location-and-source-line
# behaviour: warnings.warn.shows-a-location-once
# behaviour: warnings.simplefilter.changes-the-action
# behaviour: warnings.catch_warnings.records-messages
# volatile: cwd
# known-failure[raw]: warnings show the file name as it was typed instead of the full path
# known-signature[raw]: stderr line 1: expected '<cwd>/case.py:15: UserWarning: careful', got 'case.py:15: UserWarning: careful'
# known-about[raw]: warnings.warn
# known-failure[built]: a built app shows the file name alone, because the path on the computer that built it says nothing on another one
# known-signature[built]: stderr line 1: expected '<cwd>/case.py:15: UserWarning: careful', got 'case.py:15: UserWarning: careful'
# known-about[built]: warnings.warn
import sys
import warnings


def old():
    warnings.warn("old() is deprecated", DeprecationWarning, stacklevel=2)


for _ in range(2):
    warnings.warn("careful")
old()
warnings.warn("pending", PendingDeprecationWarning)
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter("always")
    old()
    warnings.warn(RuntimeWarning("made"))
    warnings.warn("careful")
print([(item.category.__name__, str(item.message), item.lineno) for item in caught])
with warnings.catch_warnings():
    warnings.simplefilter("error", UserWarning)
    try:
        warnings.warn("now an error")
    except UserWarning as error:
        print(type(error).__name__, error)
    warnings.filterwarnings("ignore", message="quiet.*", category=UserWarning)
    warnings.warn("Quiet please")
print(repr(warnings.formatwarning("text", UserWarning, "file.py", 3, "code()")))
warnings.showwarning = lambda message, category, filename, lineno, file=None, line=None: print("hook", message, category.__name__)
warnings.warn("last")
try:
    warnings.warn("x", int)
except TypeError as error:
    print(error)
