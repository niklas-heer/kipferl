# behaviour: builtins.ascii.passes-on-errors-of-repr
class Broken:
    def __repr__(self):
        raise ValueError("no text")


class Wrong:
    def __repr__(self):
        return 3


for value in (Broken(), Wrong()):
    for convert in (ascii, "%a".__mod__, "{!a}".format):
        try:
            print(convert(value))
        except (TypeError, ValueError) as error:
            print(type(error).__name__, error)
