# behaviour: optparse.OptionError.wrong-definitions
# profiles: full
from optparse import Option, OptionConflictError, OptionError, OptionParser

for names, settings in (
    (("-v",), {"action": "zap"}),
    ((), {}),
    (("v",), {}),
    (("-vv",), {}),
    (("--",), {}),
    (("-a",), {"type": "choice"}),
    (("-a",), {"type": "choice", "choices": "ab"}),
    (("-a",), {"action": "store_true", "type": "int"}),
    (("-a",), {"color": 1}),
    (("-a",), {"action": "callback"}),
    (("-a",), {"const": 1}),
    (("-a",), {"action": "count", "nargs": 2}),
):
    try:
        print(Option(*names, **settings))
    except (OptionError, TypeError) as error:
        print(type(error).__name__, error)
parser = OptionParser()
parser.add_option("-a", "--all")
try:
    parser.add_option("-a")
except OptionConflictError as error:
    print(type(error).__name__, error)
print(Option("-a", type=int).type, Option("-a", "--foo-bar").dest, str(Option("-a", "--all")))
