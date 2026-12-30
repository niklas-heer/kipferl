# behaviour: uuid.UUID.takes-bytes-fields-and-integers
# behaviour: uuid.UUID.sets-version-and-variant
# behaviour: uuid.SafeUUID.tells-how-an-id-was-made
import uuid

data = bytes(range(240, 256))
print(uuid.UUID(bytes=data), uuid.UUID(bytes_le=data), uuid.UUID(bytes=data).bytes)
print(uuid.UUID(int=2**62 + 7), uuid.UUID(fields=(2**32 - 1, 2, 65535, 4, 255, 2**48 - 6)), uuid.UUID(hex="F" * 32))
for version in (1, 3, 4, 5):
    made = uuid.UUID(bytes=data, version=version)
    print(made, made.version, uuid.UUID(int=0, version=version), uuid.UUID("5" * 32, None, None, None, None, version))
print(uuid.UUID(int=1).is_safe, uuid.UUID(int=1, is_safe=uuid.SafeUUID.safe).is_safe, list(uuid.SafeUUID))
for arguments in (
    {}, {"int": 1, "bytes": data}, {"bytes": b"a"}, {"bytes_le": b"a"}, {"fields": (1, 2)}, {"int": -1}, {"int": 1, "version": 6}, {"int": 1, "version": 0},
    {"fields": (2**32, 0, 0, 0, 0, 0)}, {"fields": (0, 2**16, 0, 0, 0, 0)}, {"fields": (0, 0, -1, 0, 0, 0)}, {"fields": (0, 0, 0, 256, 0, 0)},
    {"fields": (0, 0, 0, 0, 256, 0)}, {"fields": (0, 0, 0, 0, 0, 2**48)},
):
    try:
        print(uuid.UUID(**arguments))
    except (TypeError, ValueError) as error:
        print(type(error).__name__, error)
