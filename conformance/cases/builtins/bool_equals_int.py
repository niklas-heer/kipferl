# behaviour: syntax.Eq.bool-is-the-number-it-stands-for
# behaviour: builtins.isinstance.bool-is-an-int
print(True == 1, 1 == True, False == 0, True == 1.0, 1.0 == True, True == 2, True == "1")
print(True != 1, 0 != False, 1.0 != True, True != 2)
ones, zeros = {True}, [False]
print({1: "a", True: "b", 1.0: "c"}, {True: 1}[1], 1 in ones, 0 in zeros, [True, 0] == [1, False])
print(True < 2, True > 0.5, 1 <= True, False < True, True >= True, sorted([True, 0, 2, False]))
print([True, 1, 0].count(1), [0, True].index(1), max(True, 0), min(False, 1), (True, 2) == (1, 2))
print(isinstance(True, int), issubclass(bool, int), isinstance(1, bool), issubclass(int, bool))
match True:
    case int(number):
        print("int", number)
