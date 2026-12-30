# behaviour: enum.Enum.asks-missing-for-unknown-values
from enum import Enum


class Answer(Enum):
    YES = "yes"
    NO = "no"

    @classmethod
    def _missing_(cls, value):
        if value == "crash":
            raise RuntimeError("crashed")
        if value == "wrong":
            return 5
        for member in cls:
            if member.value == str(value).lower():
                return member
        return None


print(Answer("YES"), Answer("No"))
for value in ("maybe", "crash", "wrong"):
    try:
        Answer(value)
    except (ValueError, RuntimeError, TypeError) as error:
        print(type(error).__name__, error)
