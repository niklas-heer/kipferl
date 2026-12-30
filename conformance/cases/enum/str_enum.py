# behaviour: enum.StrEnum.behaves-like-text
import json
from enum import StrEnum, auto


class Status(StrEnum):
    OK = auto()
    NOT_FOUND = "not found"


ok = Status.OK
print(ok, repr(ok), f"{ok}|{ok:>5}|{ok!r}", "%s" % ok, ok == "ok", "ok" == ok, ok != "x", isinstance(ok, str), Status("not found"))
print(ok.upper(), ok + "!", "[" + ok, len(ok), ok[0], "k" in ok, list(ok), ok < "z", ok * 2, ok.startswith("o"), sorted(Status))
print(json.dumps([ok, {"status": Status.NOT_FOUND}]), json.dumps({ok: 1}), Status.NOT_FOUND.split(), "ok" in Status)
print({ok: 1}[Status.OK], {status: len(status) for status in Status})
try:
    Status("nope")
except ValueError as error:
    print(error)
try:
    StrEnum("Bad", {"A": 1})
except TypeError as error:
    print(error)
