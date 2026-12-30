# behaviour: builtins.locals.order-of-the-parameters
def every(first, second=2, *rest, key, other=1, **options):
    total = 5
    return locals()


print(list(every(1, key=2)))
print(every(1, 2, 3, key=4, more=5))


def only_named(*rest, key=None):
    later = key
    return list(locals())


def closure(*rest, key):
    def inner():
        return rest, key

    return inner(), [name for name in locals() if name != "inner"]


print(only_named(1, 2))
print(closure(1, 2, key=3))
print((lambda *rest, key=1, **options: list(locals()))())
