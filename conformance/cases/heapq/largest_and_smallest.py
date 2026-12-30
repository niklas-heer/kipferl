# behaviour: heapq.nlargest.sorts-by-a-key
# behaviour: heapq.nsmallest.sorts-by-a-key
# behaviour: heapq.nlargest.takes-any-iterable
import heapq

words = ["pear", "fig", "apple", "kiwi", "date", "plum", "nut"]
for count in (-1, 0, 1, 2, 4, 7, 9):
    print(count, heapq.nlargest(count, words, key=len), heapq.nsmallest(count, words, len), heapq.nlargest(count, words), heapq.nsmallest(count, words))
print(heapq.nlargest(n=2, iterable=(number * 7 % 1000 for number in range(1000)), key=None), heapq.nsmallest(n=3, iterable=range(1000), key=lambda number: -number))
print(heapq.nlargest(3, {"a": 1, "b": 3, "c": 2}.items(), key=lambda item: item[1]), heapq.nsmallest(2, [], key=len), heapq.nlargest(1, []))
for arguments in ((2, 5), (2, [1, "a", 2])):
    try:
        print(heapq.nlargest(*arguments))
    except TypeError as error:
        print(type(error).__name__)
