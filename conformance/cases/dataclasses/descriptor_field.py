# behaviour: dataclasses.dataclass.field-with-a-descriptor
from dataclasses import dataclass


class Whole:
    def __init__(self, default):
        self.default = default

    def __set_name__(self, owner, name):
        self.name = "_" + name

    def __get__(self, owner, owner_type=None):
        return self.default if owner is None else owner.__dict__[self.name]

    def __set__(self, owner, value):
        setattr(owner, self.name, int(value))


@dataclass
class Stock:
    count: int = Whole(100)


stock = Stock()
print(stock, stock.count, stock.__dict__)
stock.count = 2.5
print(stock, Stock(7.9), Stock.count)
