# behaviour: operator.length_hint.of-iterators-that-are-generators
# known-failure: an iterator over a bytearray, a deque, an array, an OrderedDict or a class with __getitem__ gives no length hint or another one
# known-signature: stdout line 1: expected '2 [97, 98]', got '0 [97, 98]'
# known-when: the iterator comes from a bytearray, deque, array, OrderedDict or a class with __getitem__
import array
import collections
import operator


class Numbers:
    def __len__(self):
        return 2

    def __getitem__(self, index):
        return [1, 2][index]


for iterator in [iter(bytearray(b"ab")), iter(collections.deque([1, 2])), iter(Numbers()), reversed(Numbers()),
                 iter(array.array("i", [1, 2])), iter(collections.OrderedDict(a=1))]:
    print(operator.length_hint(iterator), list(iterator))
