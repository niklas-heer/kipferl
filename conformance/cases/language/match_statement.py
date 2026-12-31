# behaviour: syntax.MatchValue.compares-with-equality
# behaviour: syntax.MatchSequence.takes-lists-and-tuples-but-no-text
# behaviour: syntax.MatchAs.binds-the-matched-part
# behaviour: syntax.MatchOr.tries-each-alternative
# behaviour: syntax.MatchStar.takes-the-rest
class Color:
    RED = "red"


def describe(command):
    match command:
        case "go" | "walk" as verb:
            return f"move by {verb}"
        case Color.RED:
            return "the red one"
        case 1:
            return "one"
        case []:
            return "empty"
        case ["add", x, y] if x == y:
            return f"double {x}"
        case ["add", x, y]:
            return f"add {x} {y}"
        case [first, *rest]:
            return f"{first} then {rest}"
        case _:
            return "unknown"


for command in ("go", "walk", "red", 1, 1.0, True, [], (), ["add", 2, 2], ("add", 1, "b"), [5], ["x", 1, 2], "add", {1, 2}, range(2), None):
    print(repr(command), describe(command))


def shape(value):
    match value:
        case (int() | float() as number, [_, *_, last]):
            return number, last
        case (a, b), c:
            return a, b, c
        case whole:
            return whole


print(shape((1, [2, 3, 4])), shape(((1, 2), 3)), shape("ab"), shape([1, [2]]))
