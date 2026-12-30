# behaviour: datetime.datetime.keeps-fold-in-copies-and-pickles
# behaviour: datetime.time.keeps-fold-in-copies-and-pickles
# behaviour: datetime.datetime.is-built-from-a-pickled-state
# behaviour: datetime.date.is-built-from-a-pickled-state
# behaviour: datetime.time.is-built-from-a-pickled-state
import copy
import pickle
from datetime import date, datetime, time, timedelta, timezone

zone = timezone(timedelta(hours=2), "X")


class Appointment(datetime):
    pass


for value in (
    datetime(2024, 10, 27, 2, 30, fold=1), datetime(9999, 12, 31, 23, 59, 59, 999999, zone, fold=1),
    datetime(1, 1, 1), time(2, 30, fold=1), time(23, 59, 59, 999999, zone, fold=1), time(0), Appointment(2024, 1, 1, fold=1),
):
    print(repr(value), copy.copy(value).fold, copy.deepcopy([value])[0].fold)
    for protocol in range(6):
        loaded = pickle.loads(pickle.dumps(value, protocol))
        print(protocol, repr(loaded), type(loaded).__name__)
        print(value.__reduce_ex__(protocol))
    print(value.__reduce__())
for value in (date(2024, 2, 29), date.min, date.max, timedelta(-1, 2, 3), zone, timezone.utc):
    print(value.__reduce__(), pickle.loads(pickle.dumps(value)) == value)

state = datetime(2024, 2, 29, 1, 2, 3, 4, fold=1).__reduce_ex__(4)[1][0]
text = state.decode("latin-1")
builds = [
    [datetime, state], [datetime, text], [datetime, state, zone], [datetime, state, None], [datetime, state, 5],
    [datetime, state[:9]], [datetime, b"\0\0\x0d" + state[3:]], [datetime, b"\0\0\0" + state[3:]],
    [datetime, "\u1234" + text[1:]], [date, state[:2] + b"\x02\x1d"], [date, "\x07\xe8\x02\x1d"], [date, b"\x07\xe8\x0d\x1d"],
    [date, b"abc"], [date, "\x07\u1234\x02\x1d"], [time, b"\x81\2\3\4\5\6"], [time, "\x81\2\3\4\5\6"],
    [time, b"\x81\2\3\4\5\6", zone], [time, b"\x18\2\3\4\5\6"], [time, b"\x81\2\3\4\5"], [time, "\u1201\2\3\4\5\6"],
]
for kind, *arguments in builds:
    try:
        built = kind(*arguments)
    except Exception as error:
        print(kind.__name__, type(error).__name__, error)
    else:
        print(repr(built))
