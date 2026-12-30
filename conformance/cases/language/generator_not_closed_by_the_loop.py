# behaviour: syntax.For.leaves-a-stopped-generator-open
def numbers():
    try:
        for number in range(6):
            yield number
    finally:
        print("finally")


source = numbers()
for number in source:
    if number == 2:
        break
print(number, next(source))
for number in source:
    print("rest", number)
print(next(source, "nothing left"))
