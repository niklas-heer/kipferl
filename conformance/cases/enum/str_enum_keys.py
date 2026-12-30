# behaviour: enum.StrEnum.finds-text-keys-in-a-dict
# known-failure: the engine hashes str keys differently, and native functions want a real str
# known-signature: KeyError: <Status.OK: 'ok'>
from enum import StrEnum


class Status(StrEnum):
    OK = "ok"


print(repr(Status.OK), {"ok": 1}[Status.OK], {Status.OK: 2}["ok"], ",".join([Status.OK, "x"]), "a ok b".replace(Status.OK, "no"), {"ok"} == {Status.OK})
