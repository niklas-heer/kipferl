# behaviour: pickle.dumps.writes-the-chosen-protocol
# behaviour: pickle.loads.reads-text-of-python-2
# known-failure: Kipferl writes one format of its own for every protocol, and cannot read the data of CPython
# known-about: pickle.dumps, pickle.loads
# known-signature: ValueError: invalid pickle data
import pickle

for protocol in range(6):
    print(protocol, pickle.dumps([1, "a"], protocol=protocol))
print(pickle.dumps(range, 2), pickle.dumps(range, 2, fix_imports=False))
print(pickle.loads(b"U\x02\xc3\xa9.", encoding="utf-8"), pickle.loads(b"U\x02\xc3a.", encoding="ascii", errors="ignore"), pickle.loads(b"c__builtin__\nxrange\n.", fix_imports=True))
print(pickle.loads(b"\x80\x05\x97.", buffers=[b"outside"]))
try:
    pickle.loads(b"c__builtin__\nxrange\n.", fix_imports=False)
except ModuleNotFoundError as error:
    print(type(error).__name__, error)
