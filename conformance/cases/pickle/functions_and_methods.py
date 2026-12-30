# behaviour: pickle.dumps.stores-methods-and-nested-classes-by-name
import math
import os.path
import pickle


class Shop:
    class Item:
        price = 4

    def __init__(self):
        self.count = 2

    def total(self):
        return self.count * self.Item.price

    @staticmethod
    def name():
        return "shop"


def add_one(number):
    return number + 1


def load(value):
    return pickle.loads(pickle.dumps(value))


print(load(add_one)(1), load(math.sqrt)(9.0), load(os.path.basename)("a/b"), load(print) is print)
print(load(Shop.Item) is Shop.Item, load(Shop.Item()).price, load(Shop().total)(), load(Shop.name)())
print(load(Shop().__dict__), type(load(Shop().__dict__)).__name__)


def local():
    def inner():
        return 1

    inner()
    return inner


for value in [local(), math, {}.keys()]:
    try:
        pickle.dumps(value)
    except (AttributeError, TypeError) as error:
        print(type(error).__name__, error)
