# behaviour: syntax.Call.takes-any-number-of-keyword-names
from types import SimpleNamespace


def count(**options):
    return len(options)


class Base:
    def __init_subclass__(cls, **options):
        print("subclass", len(options))


class Keeps:
    def __init__(self, **options):
        self.options = options


for number in range(70_000):
    count(**{f"name_{number}": number})
options = {f"key_{number}": number for number in range(70_000)}
print(count(**options), len(Keeps(**options).options), SimpleNamespace(**options).key_69999)
print("{key_5} {key_65536}".format(**options))


class Child(Base, **options):
    pass


print(Child.__name__)
