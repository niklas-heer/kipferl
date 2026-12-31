# behaviour: syntax.While.runs-else-unless-it-breaks
# behaviour: syntax.For.keeps-its-variable-and-runs-else
# behaviour: syntax.Break.leaves-the-innermost-loop
# behaviour: syntax.Continue.goes-on-with-the-next-round
def search(items, wanted):
    for position, item in enumerate(items):
        if item == wanted:
            print("found at", position)
            break
    else:
        print("not found")


search("abc", "b")
search("abc", "z")
search("", "z")
count = 5
while count:
    count -= 1
    if count == 3:
        continue
    print(count)
else:
    print("counted down")
while True:
    count += 1
    if count > 2:
        break
print(count)
for row in range(3):
    for column in range(3):
        if column == row:
            break
        print(row, column)
    if row == 1:
        continue
    print("end of row", row)
print(row, column)
numbers = [1, 2, 3]
for number in numbers:
    if number < 3:
        numbers.append(number * 10)
print(numbers)
for i in range(3):
    print(i, end=" ")
    i = 10
print(i)
for _ in range(2):
    try:
        continue
    finally:
        print("finally")
