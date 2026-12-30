# behaviour: array.array.rounds-f-items-to-32-bits
from array import array

singles = array("f", [0.1, 16777217, 1e100, -1e100, 1e-46, True])
print(singles, singles[0], singles.tolist(), 0.1 in singles, singles == array("f", singles))
singles.append(1 / 3)
singles[0] = 2 / 3
print(singles[0], singles[-1])
print(array("d", [0.1, 3, 10**17]), array("d", array("f", [0.1])))
