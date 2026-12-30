# behaviour: bisect.bisect.compares-by-a-key
# behaviour: bisect.bisect_left.compares-by-a-key
# behaviour: bisect.insort.compares-by-a-key
# behaviour: bisect.insort_left.compares-by-a-key
import bisect

rows = [(9, "a"), (5, "b"), (5, "c"), (5, "d"), (2, "e")]


def order(row):
    return -row[0]


for value in (10, 9, 5, 4, 0):
    print(value, bisect.bisect(rows, -value, key=order), bisect.bisect_left(rows, -value, key=order))
print(bisect.bisect_left(rows, -5, 2, key=order), bisect.bisect(rows, -5, 0, 3, key=order), bisect.bisect(a=[1, 2, 2, 3], x=2, lo=0, hi=2), bisect.bisect(a=[1, 2, 2, 3], x=0, lo=2))
bisect.insort(rows, (5, "new"), key=order)
bisect.insort_left(rows, (5, "left"), key=order)
bisect.insort(rows, (9, "right"), 0, 3, key=order)
print(rows)
try:
    bisect.bisect_left(rows, 1, -1, key=order)
except ValueError as error:
    print(error)
