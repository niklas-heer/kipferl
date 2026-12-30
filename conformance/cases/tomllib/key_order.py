# behaviour: tomllib.loads.keeps-the-order-of-the-keys
# profiles: full
import tomllib

text = """
title = "x"
b = 1
a = {q = 1, c = 2}
[z]
y = 1
[[t]]
k = 1
b = 2
[m.b.c]
x = 1
[m.a]
w = 1
[z.b]
k = 1
"""
data = tomllib.loads(text)
print(data)
print(list(data), list(data["m"]), list(data["z"]), list(data["a"]), list(data["t"][0]))
