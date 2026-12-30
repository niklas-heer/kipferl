# behaviour: builtins.AttributeError.name-and-obj
import math


class Shop:
    pass


shop = Shop()


def read():
    return shop.nmae


def call():
    return shop.opne()


for work in (read, call, lambda: getattr(shop, "x"), lambda: Shop.y, lambda: "text".z, lambda: math.w):
    try:
        work()
    except AttributeError as error:
        print(type(error).__name__, error.name, error.obj is shop, error.obj is Shop, error.obj is math, error)

error = AttributeError("gone", name="price", obj=shop)
print(error.args, error.name, error.obj is shop)
error = AttributeError("gone")
print(error.args, error.name, error.obj)
error.name = "later"
print(error.name)
try:
    AttributeError("gone", other=1)
except TypeError as error:
    print("TypeError", error)
