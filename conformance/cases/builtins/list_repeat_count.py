# behaviour: builtins.list.repeat-count-beyond-32-bits
print(list() * 2**32, [1] * -(2**32), [1] * -(2**32 - 1), [1, 2] * 2, 2 * [3], [4] * True)
