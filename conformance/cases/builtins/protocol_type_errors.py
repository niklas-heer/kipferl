# behaviour: builtins.len.type-without-the-method
def show(function, *arguments):
    try:
        print(function(*arguments))
    except Exception as error:
        print(type(error).__name__, error)


class Plain:
    pass


generator = (item for item in [1])
print(next(generator))
values = [1, None, 1.5, True, Plain(), Plain, generator]
for value in values:
    show(len, value)
for value in [1, None, Plain(), Plain]:
    show(iter, value)
    show(reversed, value)
for value in [1, [1], Plain()]:
    show(next, value)
    show(next, value, "default")
for value in ["a", None, [], Plain()]:
    show(abs, value)
    show(round, value)
    show(divmod, value, 1)
    show(lambda operand: -operand, value)
    show(lambda operand: ~operand, value)
for value in [[], {}, set(), ([],)]:
    show(hash, value)
show(reversed, {1, 2})
show(reversed, generator)
print(abs(True), -True, round(True))
