# behaviour: builtins.format.writes-both-parts-of-a-complex-number
for value in (1 + 2j, -1.5 - 2.25j, 2j, 0j, 12345.678 + 3j):
    print([format(value, spec) for spec in ("", ">20", "*^20", "20", ".2f", "10.2f", ">20.3e", "+.1f", " .1f", ",.2f", "g", ".3g", "+", "#.0f")])
for spec in ("d", "s", "=10", "010.2f", "%"):
    try:
        print(format(1 + 2j, spec))
    except ValueError as error:
        print(error)
