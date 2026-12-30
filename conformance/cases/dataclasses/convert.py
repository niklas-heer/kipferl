# behaviour: dataclasses.asdict.converts-nested-values
# behaviour: dataclasses.astuple.converts-nested-values
# behaviour: dataclasses.replace.copies-with-changes
from dataclasses import asdict, astuple, dataclass, field, is_dataclass, replace


@dataclass
class Item:
    name: str
    size: int = 0


@dataclass
class Order:
    first: Item
    items: list = field(default_factory=list)
    by_name: dict = field(default_factory=dict)
    pair: tuple = ()


order = Order(Item("a"), [Item("b", 1), 2], {"c": Item("c")}, (Item("d"), "e"))
print(asdict(order))
print(astuple(order))
print(asdict(Item("a", 1), dict_factory=lambda pairs: sorted(pairs)))
print(astuple(Item("a", 1), tuple_factory=list))
copy = asdict(order)
copy["items"].append(3)
print(len(order.items), order.items is not replace(order).items, replace(order, first=Item("z")).first)
print(is_dataclass(Item), is_dataclass(Item("a")), is_dataclass(int), is_dataclass(3))
for call in (lambda: asdict(3), lambda: astuple(Item), lambda: replace(3), lambda: replace(Item("a"), wrong=1)):
    try:
        call()
    except TypeError as error:
        print(type(error).__name__)


@dataclass
class Fixed:
    x: int = field(init=False, default=1)


try:
    replace(Fixed(), x=2)
except ValueError as error:
    print(error)
