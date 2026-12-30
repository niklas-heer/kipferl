# behaviour: syntax.ClassDef.error-in-set-name-has-a-note
class Strict:
    def __set_name__(self, owner, name):
        raise ValueError(f"no {name}")


try:
    class Box:
        size = Strict()
except ValueError as error:
    print(type(error).__name__, error, error.__notes__)
