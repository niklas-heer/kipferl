# behaviour: pickle.dumps.splits-large-data-into-frames-and-batches
import binascii
import pickle

values = {
    "1000 items": list(range(1000)),
    "1001 items": list(range(1001)),
    "2500 pairs": {number: str(number) for number in range(2500)},
    "long text": "y" * 70000,
    "long bytes": [b"z" * 70000, 1],
    "many texts": ["q" * 40000, "r" * 40000, "t" * 40000, "small"],
    "many values": [None] * 70000,
    "300 texts": [f"text {number}" for number in range(300)] * 2,
}
for name, value in values.items():
    for protocol in range(6):
        data = pickle.dumps(value, protocol)
        print(name, protocol, len(data), binascii.crc32(data), pickle.loads(data) == value)
