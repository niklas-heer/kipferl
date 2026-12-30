# behaviour: sys.version_info.is-a-tuple
# behaviour: sys.float_info.is-a-tuple
import json
import sys

for record in (sys.version_info, sys.float_info):
    plain = tuple(record)
    print(type(record).__name__, isinstance(record, tuple), json.dumps(record) == json.dumps(plain), record == plain)
    print(hash(record) == hash(plain), record + () == plain, type(record + ()).__name__, record[0] == plain[0], len(record) == len(plain))
version = sys.version_info
major, minor, *rest = version
print(major, minor, version >= (3, 8), version < (4,), version[:2] == (3, 12), version > (3, 12), version.index(12), version.releaselevel)
print("%d.%d" % version[:2], ".".join(str(part) for part in version[:2]))
