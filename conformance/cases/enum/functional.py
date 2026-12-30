# behaviour: enum.Enum.is-callable-to-make-a-new-class
from enum import Enum, Flag, IntEnum, StrEnum

Animal = Enum("Animal", "CAT DOG, BIRD")
print(list(Animal), Animal.DOG, Animal)
print(list(Enum("Pair", [("A", 1), ("B", "two")])), list(Enum("Map", {"X": 5})), list(Enum("From", ["P", "Q"], start=7)))
print(list(IntEnum("Number", "ONE TWO")), list(StrEnum("Text", "ONE")), list(Flag("Bits", "A B C")))
