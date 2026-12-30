# behaviour: sys.setrecursionlimit.deep-calls-with-many-variables
import sys


def wide(n, a=1, b=2, c=3, d=4, e=5, f=6, g=7, h=8, i=9, j=10, k=11, m=12):
    p = q = r = s = t = u = v = w = x = y = z = n
    if n == 0:
        return a + m
    return wide(n - 1) + z - y + x - w + v - u + t - s + r - q + p - n


print(wide(900))

sys.setrecursionlimit(20000)
print(wide(5000))
