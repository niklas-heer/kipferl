# behaviour: re.Match.groupdict.returns-named-groups
# behaviour: re.Match.group.accepts-a-name
# profiles: full
import re

found = re.search(r"(?P<key>\w+)=(?P<value>\d+)?", "size= 12")
print(found.group("key"), found.group("value"), found["key"], found.groupdict(), found.groupdict("none"))
print(found.span("key"), found.start("value"))
try:
    found.group("missing")
except IndexError as error:
    print(type(error).__name__, error.args)
