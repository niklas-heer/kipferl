# behaviour: uuid.UUID.has-the-state-of-cpython-in-a-pickle
# behaviour: uuid.UUID.copies-keep-is-safe
import copy
import pickle
import uuid

for text in (
    "12345678-1234-5678-1234-567812345678", "ffffffff-ffff-ffff-ffff-ffffffffffff", "00000000-0000-0000-0000-000000000000",
    "00000000-0000-0000-7fff-ffffffffffff", "00000000-0000-0000-8000-000000000000", "00000000-0000-0001-0000-000000000000",
    "80000000-0000-0000-0000-000000000001",
):
    for is_safe in (uuid.SafeUUID.unknown, uuid.SafeUUID.safe, uuid.SafeUUID.unsafe):
        value = uuid.UUID(text, is_safe=is_safe)
        for protocol in range(6):
            data = pickle.dumps(value, protocol)
            loaded = pickle.loads(data)
            print(protocol, loaded, loaded.is_safe, loaded == value)
            # The number is the same in every file.
            print(data[data.index(b"int"):])
        print(copy.copy(value), copy.deepcopy([value])[0].is_safe)

# Python 2 and protocol 0 write the number as text.
print(pickle.loads(pickle.dumps(uuid.UUID(int=5), 0)), uuid.UUID(int=5).__reduce_ex__(4)[2])
