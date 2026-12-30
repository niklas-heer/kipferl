# behaviour: datetime.timedelta.normalizes-and-calculates-exactly
from datetime import timedelta

print(repr(timedelta(days=1.5, hours=-3, milliseconds=2)), repr(timedelta(0)), repr(timedelta(seconds=-1)))
span = timedelta(hours=26, minutes=3, seconds=4, microseconds=5)
print(span.days, span.seconds, span.microseconds, span.total_seconds())
print(span + timedelta(1), span - timedelta(2), -span, abs(-span), bool(timedelta()), bool(span))
print(span * 2, 3 * span, span * 0.5, span / 2, span // 7, span / timedelta(hours=1))
print(span // timedelta(hours=5), span % timedelta(hours=5), divmod(span, timedelta(hours=5)))
print(timedelta(microseconds=5) / 2, timedelta(microseconds=7) / 2, timedelta(microseconds=0.5))
print(span > timedelta(1), span == timedelta(0, 93784, 5), sum([span, span], timedelta()))
print(timedelta.min, timedelta.max, timedelta.resolution, max(span, timedelta(2)))
for action in (lambda: span + 1, lambda: span < 1, lambda: span * "2", lambda: timedelta(days="1")):
    try:
        action()
    except TypeError as error:
        print(error)
for action in (lambda: span / 0, lambda: span // timedelta(0), lambda: span % timedelta(0), lambda: span / timedelta(0)):
    try:
        action()
    except ZeroDivisionError as error:
        print(error)
try:
    timedelta(days=1_000_000_000)
except OverflowError as error:
    print(error)
