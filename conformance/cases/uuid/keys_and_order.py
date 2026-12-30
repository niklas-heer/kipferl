# behaviour: uuid.UUID.is-a-key-of-a-dict
# behaviour: uuid.UUID.has-an-order
import uuid

first, second = uuid.UUID(int=1), uuid.UUID(int=2)
names = {first: "first", second: "second"}
print(names[uuid.UUID(int=1)], names[uuid.UUID("00000000-0000-0000-0000-000000000002")], len({first, uuid.UUID(int=1)}))
print(first < second, first <= first, first > second, second >= first, first == uuid.UUID(int=1), first != second, first == 1)
print(sorted([second, first]), max(first, second), hash(first) == hash(uuid.UUID(int=1)))
try:
    print(first < 5)
except TypeError as error:
    print(error)
