# behaviour: datetime.datetime.fromisoformat.reads-iso-8601-variants
from datetime import date, datetime, time

for text in (
    "2024-05-06",
    "2024-05-06T07:08:09",
    "2024-05-06 07:08",
    "2024-05-06T07:08:09.5",
    "2024-05-06T07:08:09.123456789",
    "20240506T070809Z",
    "2024-05-06T07:08:09+02:00",
    "2024-05-06T07-0330",
    "2024-W19-1T01",
):
    print(text, repr(datetime.fromisoformat(text)))
print(repr(date.fromisoformat("2024-05-06")), date.fromisoformat("20240506"), date.fromisoformat("2024-W01"))
print(repr(time.fromisoformat("T07:08")), repr(time.fromisoformat("070809,25+01:00")))
for kind, text in (
    (datetime, "yesterday"),
    (datetime, "2024-5-6"),
    (datetime, "2024-05-06T25:00"),
    (datetime, "2024-05-06T7:00"),
    (date, "2024-02-30"),
    (date, "2024-05-06T00:00"),
    (time, "12:3"),
):
    try:
        kind.fromisoformat(text)
    except ValueError as error:
        print(error)
try:
    date.fromisoformat(20240506)
except TypeError as error:
    print(error)
