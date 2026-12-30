# behaviour: array.array.index.takes-a-part-to-search
# behaviour: array.array.remove.names-the-missing-value
import array

numbers = array.array("i", [1, 2, 1, 3])
print(numbers.index(1), numbers.index(1, 1), numbers.index(1, -3), numbers.index(3, 0, 4))
for call in (lambda: numbers.index(1, 3), lambda: numbers.index(3, 0, 3), lambda: numbers.index(9), lambda: numbers.remove(9)):
    try:
        print(call())
    except ValueError as error:
        print(error)
print(numbers)
