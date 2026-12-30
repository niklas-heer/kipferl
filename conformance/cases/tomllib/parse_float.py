# behaviour: tomllib.loads.hands-floats-to-a-function
# behaviour: tomllib.load.hands-floats-to-a-function
# profiles: full
import io
import tomllib

text = """
a = 1_000.50
b = [+3e5, -0.0, { c = 6.02_2e2_3, i = 5 }]
[t]
x = -inf
y = nan
[u]
z = 2.50
[t.v]
w = 0.1
s = "1.5"
"""
seen = []


def number(found):
    seen.append(found)
    return len(seen)


print(tomllib.loads(text, parse_float=str))
print(tomllib.loads(text, parse_float=number), seen)
print(tomllib.load(io.BytesIO(text.encode()), parse_float=lambda found: (found,))["t"])
print(tomllib.loads("a = 1.50", parse_float=float), tomllib.loads("a = 1.50"))
for wrong in (int, lambda found: [found], lambda found: {}):
    try:
        print(tomllib.loads(text, parse_float=wrong))
    except ValueError as error:
        print(type(error).__name__, error)
