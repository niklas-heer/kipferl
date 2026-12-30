# behaviour: syntax.MatchMapping.captures-values
# known-failure: mapping patterns do not capture values
# known-signature: NameError: name 'x' is not defined
def describe(event):
    match event:
        case {"type": "move", "to": [x, y], **rest}:
            return ("move", x, y, sorted(rest.items()))
        case {"type": kind}:
            return ("other", kind)
        case {}:
            return "mapping"
        case _:
            return "no mapping"


print(describe({"type": "move", "to": [3, 4], "speed": 2}))
print(describe({"type": "stop", "to": [1]}))
print(describe({"to": 1}))
print(describe([("type", "move")]))
