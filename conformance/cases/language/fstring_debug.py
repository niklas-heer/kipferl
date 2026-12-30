# behaviour: syntax.FormattedValue.equals-sign-shows-expression
name = "Ada"
width = 7
print(f"{name=}")
print(f"{ name = }")
print(f"{width * 2 = :>5}|{name=!s:^9}|{name = :>8}")
