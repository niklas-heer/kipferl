# behaviour: builtins.hash.whole-float-equals-int
for number in [2.0, -3.0, 0.0, -0.0, 1e15, True]:
    print(number, hash(number))
twos, halves = {2}, {1.5}
print({2: "int", 2.0: "float"}, 2.0 in twos, len({0, 0.0, -0.0, False}), 1.5 in halves, 2 in halves)
