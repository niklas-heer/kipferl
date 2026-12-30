# behaviour: bisect.bisect_right.compares-by-a-key
# behaviour: bisect.insort_right.compares-by-a-key
import bisect

words = ["a", "bb", "cc", "ddd", "eeeee"]
for size in range(7):
    print(size, bisect.bisect_right(words, size, key=len), bisect.bisect_right(a=words, x=size, lo=1, hi=3, key=len))
bisect.insort_right(words, "xx", key=len)
bisect.insort_right(words, "", 2, 4, key=len)
print(words)
