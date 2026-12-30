# behaviour: builtins.float.accepts-underscores-between-digits
# known-failure: float() raises ValueError for a number with underscores, remove them first
# known-signature: ValueError: could not convert string to float: '1_000.5'
print(float("1_000.5"), int("1_000"))
