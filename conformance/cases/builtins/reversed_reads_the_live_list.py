# behaviour: builtins.reversed.reads-the-list-at-every-step
numbers = [1, 2, 3]
seen = []
for number in reversed(numbers):
    seen.append(number)
    numbers[0] = 9
print(seen)

backwards = reversed(numbers)
print(next(backwards))
numbers.clear()
print(list(backwards))
numbers.extend([4, 5, 6])
print(list(backwards))

backwards = reversed(numbers)
numbers.append(7)
print(list(backwards), type(backwards).__name__)
print(list(numbers.__reversed__()), iter(backwards) is backwards)
print(list(reversed([])))
