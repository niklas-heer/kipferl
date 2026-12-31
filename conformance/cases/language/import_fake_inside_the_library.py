# behaviour: sys.modules.changes-what-a-library-module-gets-while-it-loads
# profiles: full
# known-failure: A built-in module gets the real built-in modules while it loads, whatever is in sys.modules
# known-signature: stdout line 1: expected 'ModuleNotFoundError import of locale halted; None in sys.modules', got 'calendar'
# known-when: the program puts its own object into sys.modules
import sys

sys.modules["locale"] = None
try:
    import calendar

    print(calendar.__name__)
except ImportError as error:
    print(type(error).__name__, error)
