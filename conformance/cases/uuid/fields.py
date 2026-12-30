# behaviour: uuid.UUID.checks-its-text
# behaviour: uuid.UUID.version.needs-the-standard-variant
import uuid

print(uuid.UUID("00000000-0000-0000-0000-0000000000ff").int)
for text in (
    "12345678-1234-4678-9234-567812345678", "12345678123456781234567812345678",
    "{12345678-1234-1678-a234-567812345678}", "urn:uuid:12345678-1234-5678-b234-567812345678",
    "ABCDEF00-0000-0000-0000-000000000000",
):
    value = uuid.UUID(text)
    print(value, value.version, value.hex, value.bytes == bytes([int(value.hex[i:i + 2], 16) for i in range(0, 32, 2)]))
for text in ("1234", "+1" * 16, "g" * 32, "12345678-1234-4678-9234-5678123456789"):
    try:
        print(uuid.UUID(text))
    except ValueError as error:
        print(type(error).__name__, error.args)
first = uuid.uuid4()
print(first.version, first != uuid.uuid4())
