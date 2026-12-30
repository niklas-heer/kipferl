# behaviour: tomllib.loads.returns-dates-and-special-floats
# behaviour: tomllib.load.needs-a-binary-file
# profiles: full
import io
import tomllib

print(tomllib.loads("a = inf\nb = -inf\nc = nan\nd = 1.0\ne = 1e22\nf = 0.1\ng = 9223372036854775807"))
print(tomllib.loads("a = 1979-05-27T07:32:00Z\nb = 1979-05-27T07:32:00.5-07:00\nc = 1979-05-27 07:32:00"))
print(tomllib.loads("a = 1979-05-27\nb = 07:32:00\nc = [1979-05-27, {d = inf, e = 07:32:00.25}]"))
print(tomllib.loads('[t]\n"" = 1\n"\\u0000" = "\\u0000"\n"\u00fc" = \'a\\b"\''))
print(tomllib.load(io.BytesIO("a = '\u00fc'".encode())))
for action in (lambda: tomllib.loads(b"a = 1"), lambda: tomllib.load(io.StringIO("a = 1"))):
    try:
        print(action())
    except TypeError as error:
        print(type(error).__name__, error.args)
