# behaviour: builtins.list.sort.calls-key-once-and-detects-changes
calls = []


def key(value):
    calls.append(value)
    return -value


values = [3, 1, 2]
values.sort(key=key, reverse=True)
print(values, calls)


def grow(value):
    values.append(value)
    return value


try:
    values.sort(key=grow)
except ValueError as error:
    print(error, values)
