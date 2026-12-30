# behaviour: copy.deepcopy.shares-methods-in-native-code
# behaviour: copy.copy.shares-methods-in-native-code
# behaviour: copy.deepcopy.copies-the-object-of-a-method
import copy
from array import array
from collections import OrderedDict, defaultdict, deque

numbers = []
copy.deepcopy(numbers.append)(1)
copy.deepcopy([numbers.append])[0](2)
copy.copy(numbers.append)(3)
print(numbers)

names = {}
copy.deepcopy(names.update)(a=1)
print(names)

for make, method, argument in (
    (set, "add", 1),
    (bytearray, "append", 65),
    (deque, "append", 1),
    (OrderedDict, "update", {"a": 1}),
    (lambda: defaultdict(list), "update", {"a": 1}),
    (lambda: array("i"), "append", 1),
):
    value = make()
    copy.deepcopy(getattr(value, method))(argument)
    print(type(value).__name__, len(value))

method = numbers.append
print(copy.deepcopy(method) is method, copy.copy(method) is method)
print(copy.deepcopy("text".upper)(), copy.deepcopy((5).bit_length)())


class Basket:
    def __init__(self):
        self.items = []

    def add(self, item):
        self.items.append(item)


basket = Basket()
add = copy.deepcopy(basket.add)
add("pear")
print(basket.items, add.__self__.items, copy.copy(basket.add).__self__ is basket)
