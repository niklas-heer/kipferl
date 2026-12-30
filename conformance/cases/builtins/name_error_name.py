# behaviour: builtins.NameError.name-of-the-variable
# behaviour: builtins.UnboundLocalError.name-of-the-variable
def missing():
    return prcie


def unbound():
    print(count)
    count = 1


def free():
    def inner():
        return later

    result = inner()
    later = 1
    return result


for work in (missing, unbound, free):
    try:
        work()
    except NameError as error:
        print(type(error).__name__, error.name, "|", error)

print(NameError("gone", name="price").name, NameError("gone").name)
print(UnboundLocalError("gone", name="price").name, UnboundLocalError("gone").name)
print(NameError("gone", name="price").args)
