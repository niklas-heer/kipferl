# behaviour: syntax.BinOp.names-the-operand-types
operations = [
    lambda: 1 + "a",
    lambda: "a" + 1,
    lambda: [1] + 1,
    lambda: (1,) + [1],
    lambda: "a" * "b",
    lambda: [1] * 1.5,
    lambda: None - 1,
    lambda: 1.5 & 1,
    lambda: 2 ** "a",
    lambda: divmod(1, "a"),
    lambda: 1 < "a",
    lambda: "%d" % "a",
    lambda: "%.1f" % None,
]
for operation in operations:
    try:
        operation()
    except TypeError as error:
        print(type(error).__name__, error)
