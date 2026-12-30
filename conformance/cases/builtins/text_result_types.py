# behaviour: builtins.str.refuses-results-that-are-not-text
class Wrong:
    def __repr__(self):
        return ["a"]

    def __str__(self):
        return 3


wrong = Wrong()
for convert in (str, repr, "{}".format, "{!r}".format, "%s".__mod__, "%r".__mod__, print):
    try:
        print(convert(wrong))
    except TypeError as error:
        print(type(error).__name__, error)
for container in ([wrong], (wrong,), {1: wrong}, {wrong: 1}):
    try:
        print(str(container))
    except TypeError as error:
        print(type(error).__name__, error)
try:
    print(f"{wrong}")
except TypeError as error:
    print(type(error).__name__, error)
