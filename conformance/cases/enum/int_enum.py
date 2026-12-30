# behaviour: enum.IntEnum.behaves-like-a-number
import json
from enum import IntEnum


class Level(IntEnum):
    INFO = 10
    WARNING = 20
    ERROR = 30


low, high = Level.INFO, Level.ERROR
print(low, repr(low), f"{low}|{low:>5}|{low:03d}", "%s %d" % (low.name, low.value), low < high, low >= 10, 5 < low, max(Level))
print(low + 1, 1 + low, high - low, high // 7, high % 7, 100 - low, -low, low * 2, low / 4, abs(low), low == 10, 10 == low, low != 10)
print(isinstance(low, int), issubclass(Level, int), Level(20), sorted([high, 15, low]), sum(Level), hash(low) == hash(10))
print({10: "ten"}[low], {low: "low"}[10], [10].index(low), 10 in Level, bool(Level.INFO), low | 1, low & 2, low ^ 3, low << 1, ~low)
print(json.dumps({"level": low, "all": list(Level)}), json.dumps({low: 1}), low.bit_length(), divmod(high, low))
try:
    Level(11)
except ValueError as error:
    print(error)
