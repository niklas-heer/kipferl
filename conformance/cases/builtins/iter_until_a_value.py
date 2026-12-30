# behaviour: builtins.iter.calls-a-function-until-a-value
import io

print(list(iter(iter([3, 2, 1, 0, 5]).__next__, 0)))
stream = io.StringIO("one\ntwo\n\nthree\n")
print([line.strip() for line in iter(stream.readline, "\n")], stream.read())
data = io.BytesIO(b"abcdefgh")
print(*iter(lambda: data.read(3), b""))


def stop_early():
    raise StopIteration


def fail():
    raise KeyError("lost")


calls = iter(stop_early, 1)
print(iter(calls) is calls, next(calls, "end"), next(calls, "end"), type(calls).__name__)
for attempt in [lambda: next(iter(fail, 1)), lambda: iter(5, 1), lambda: iter(), lambda: iter(1, 2, 3)]:
    try:
        attempt()
    except Exception as error:
        print(type(error).__name__, error)
