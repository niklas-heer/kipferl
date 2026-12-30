# behaviour: string.Formatter.can-be-extended
from string import Formatter


class Default(Formatter):
    def get_value(self, key, args, kwargs):
        if isinstance(key, str):
            return kwargs.get(key, "<" + key + ">")
        return super().get_value(key, args, kwargs)

    def format_field(self, value, spec):
        if spec == "loud":
            return str(value).upper() + "!"
        return super().format_field(value, spec)


formatter = Default()
print(formatter.format("{0} {name} {word:loud} {{x}} {0!r:>5}", "a", word="hi"))
print(formatter.format("{items[1]} {width:{size}}|", items=["p", "q"], width="w", size=4))
print(list(Formatter().parse("a{b!r:c}d{{}}{}")), Formatter().format("{:>4}|{:<4}|", 1, 2))
print(Formatter().vformat("{0}-{x}", (1,), {"x": 2}))
for text in ("{", "}", "{0", "{a!}"):
    try:
        Formatter().format(text, 1)
    except ValueError as error:
        print(error)
