# behaviour: datetime.datetime.strftime.asks-the-tzinfo-in-the-order-of-the-format
# behaviour: datetime.time.strftime.asks-the-tzinfo-in-the-order-of-the-format
from datetime import datetime, time, timedelta, tzinfo


class Zone(tzinfo):
    def __init__(self, offset):
        self.offset = offset

    def utcoffset(self, moment):
        print("utcoffset", end=" ")
        return self.offset

    def dst(self, moment):
        print("dst", end=" ")

    def tzname(self, moment):
        print("tzname", end=" ")
        return "N%z"


class Broken(Zone):
    def dst(self, moment):
        raise LookupError("no rules")


for offset in (None, timedelta(hours=1), timedelta(hours=-1, seconds=7)):
    for value in (datetime(2020, 1, 2, tzinfo=Zone(offset)), time(3, 4, tzinfo=Zone(offset)), datetime(2020, 1, 2), time(1)):
        for form in ("%Z %z", "%z %Z", "%:z", "%z %:z %z", "z %H", "%%z %H", "%%Z", "%z%Z%Z"):
            print(repr(form), repr(value.strftime(form)))
try:
    print(datetime(2020, 1, 2, tzinfo=Broken(None)).strftime("%Y"))
except LookupError as error:
    print("LookupError", error)
