# behaviour: builtins.object.repr-names-the-module-and-the-class
import re


def show(value):
    print(re.sub("0x[0-9a-f]+", "0x", repr(value)))


class Plain:
    class Inner:
        pass

    def method(self):
        pass

    @classmethod
    def build(cls):
        pass


class Elsewhere:
    __module__ = "shop.items"


def make():
    class Local:
        pass

    return Local()


for value in [Plain(), Plain.Inner(), make(), Elsewhere(), Elsewhere, object(), Plain().method, Plain.build, len, [].append]:
    show(value)
show(f"{Plain()} {Plain()!r:.18}")
print(Plain().method(), Plain.build())
print(object.__repr__(Plain()).startswith("<__main__.Plain object at 0x"))
