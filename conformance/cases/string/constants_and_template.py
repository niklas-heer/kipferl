# behaviour: string.Template.substitutes-names
import string
from string import Template

print(string.ascii_letters, string.digits, string.hexdigits, string.octdigits, repr(string.whitespace))
print(string.punctuation, len(string.printable), string.ascii_lowercase[:3], string.ascii_uppercase[-3:])
print(string.capwords("  hello   big world "), string.capwords("a-b c-d", "-"))
template = Template("$who likes ${what}s for $$5, $who!")
print(template.substitute(who="Tim", what="jam"), template.substitute({"who": "A", "what": "b"}, who="C"))
print(template.safe_substitute(who="Tim"), template.template, template.is_valid(), template.get_identifiers())
print(Template("cost: $5").safe_substitute(), Template("$Näh").safe_substitute(N="x"))
try:
    template.substitute(who="Tim")
except KeyError as error:
    print(repr(error))
try:
    Template("line\ncost: $5").substitute()
except ValueError as error:
    print(error)


class Percent(Template):
    delimiter = "%"


print(Percent("%name is $5 at 100%%").substitute(name="It"))
