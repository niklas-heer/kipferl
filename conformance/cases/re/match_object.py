# behaviour: re.Match.groups.reports-every-group
# behaviour: re.Match.group.accepts-numbers-and-names
# behaviour: re.Match.span.reports-character-positions
# behaviour: re.Match.expand.fills-a-template
import re

found = re.search(r"(?P<key>\w+)=(?P<value>\d+)?(;)?", "é: size= next")
print(repr(found))
print(found.group(), found.group(0), found.group("key"), found.group(1, 2, "value"))
print(found["key"], found[0], found[2])
print(found.groups(), found.groups("none"))
print(found.groupdict(), found.groupdict(default=0))
print(found.span(), found.span("key"), found.span(2), found.start(1), found.end("key"), found.start("value"))
print(found.string, found.re.pattern, found.pos, found.endpos, found.lastindex, found.lastgroup, found.regs)
print(found.expand(r"<\1|\g<key>|\2|\g<0>>\n"))
print(bool(found), re.search("z", "abc"))
for group in (4, -1, "missing", 1.5):
    try:
        found.group(group)
    except IndexError as error:
        print(type(error).__name__, error.args)
