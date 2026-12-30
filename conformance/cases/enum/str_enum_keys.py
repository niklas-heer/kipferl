# behaviour: enum.StrEnum.finds-text-keys-in-a-dict
# known-failure: native functions want a real str
# known-signature: TypeError: expected 'str', got 'Status'
from enum import StrEnum


class Status(StrEnum):
    OK = "ok"


print(repr(Status.OK), {"ok": 1}[Status.OK], {Status.OK: 2}["ok"], ",".join([Status.OK, "x"]), "a ok b".replace(Status.OK, "no"), {"ok"} == {Status.OK})
