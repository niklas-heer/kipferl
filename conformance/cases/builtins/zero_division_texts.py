# behaviour: builtins.ZeroDivisionError.names-the-operation
operations = [
    lambda a, b: a / b,
    lambda a, b: a // b,
    lambda a, b: a % b,
    lambda a, b: divmod(a, b),
]
for operation in operations:
    for a, b in [(1, 0), (1.0, 0), (1, 0.0), (True, False)]:
        try:
            operation(a, b)
        except ZeroDivisionError as error:
            print(type(error).__name__, error)
for base in [0, 0.0]:
    try:
        base**-1
    except ZeroDivisionError as error:
        print(type(error).__name__, error)
try:
    10.0**400
except OverflowError as error:
    print(type(error).__name__, error)
