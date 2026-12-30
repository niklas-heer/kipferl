# behaviour: pwd.getpwuid.gives-a-tuple
# behaviour: grp.getgrgid.gives-a-tuple
# profiles: full
import grp
import json
import pwd

for entry in (pwd.getpwuid(0), grp.getgrgid(0)):
    plain = tuple(entry)
    print(type(entry).__name__, isinstance(entry, tuple), json.dumps(entry) == json.dumps(plain), entry == plain, len(entry))
    print(entry + (1,) == plain + (1,), entry[0], entry.index(0, 1), entry.count(0), type(entry[:2]).__name__)
name, password, number, *rest = pwd.getpwuid(0)
print(name, number, hash(pwd.getpwuid(0)) == hash(tuple(pwd.getpwuid(0))))
