# behaviour: syntax.Call.unpacks-a-single-star-argument-after-the-keywords
def show(*args, **options):
    return args, options


class Shown:
    def show(self, *args, **options):
        return args, options


def numbers():
    print("numbers start")
    yield 1
    print("numbers end")


def option():
    print("option")
    return 2


items = [1]
print(show(*items, option=items.append(2)))
print(Shown().show(*items, option=items.append(3)))
print(show(0, *items, option=items.append(4)))
print(show(*items, *items, option=items.append(5)))
print(show(*numbers(), option=option()))
print(show(*numbers(), **{"option": option()}))
print(show(*"ab"), show(*{3: 4}), show(*()), show(*range(3)), show(*[7] * 300)[0][-1])
for call in (lambda: show(*3), lambda: show(*3, option=option()), lambda: show(1, *None)):
    try:
        print(call())
    except TypeError as error:
        print(type(error).__name__, error)
