# behaviour: copy.copy.gives-the-state-to-the-object
# behaviour: copy.deepcopy.gives-the-state-to-the-object
# behaviour: copy.deepcopy.keeps-cycles-through-reduce
import copy
import enum
import os
import sys


class Tracked:
    def __init__(self, answer):
        self.answer = answer
        self.extra = [1]

    def __getstate__(self):
        return self.answer

    def __setstate__(self, state):
        self.given = state


class Slots:
    __slots__ = ("a", "b")


class Named(dict):
    pass


class Members(set):
    pass


class Color(enum.Enum):
    RED = 1


class Failed(Exception):
    def __init__(self, message):
        super().__init__(message)
        self.code = 5


class Node:
    def __reduce__(self):
        return Node, (), {"link": self.link}


for answer in (0, False, None, {}, "text", {"a": 1}):
    print(repr(answer), copy.copy(Tracked(answer)).__dict__, copy.deepcopy(Tracked(answer)).__dict__)

slots = Slots()
slots.a = [1]
shallow, deep = copy.copy(slots), copy.deepcopy(slots)
print(shallow.a is slots.a, deep.a is slots.a, deep.a)
for copied in (shallow, deep):
    try:
        print(copied.b)
    except AttributeError as error:
        print(type(error).__name__, error)

for value in (Named(a=[1]), Members([1]), Failed("no")):
    value.extra = [1]
    for copied in (copy.copy(value), copy.deepcopy(value)):
        print(type(copied).__name__, copied, copied.extra is value.extra, copied.extra)
print(copy.copy(Color.RED) is Color.RED, copy.deepcopy([Color.RED])[0] is Color.RED)

node = Node()
node.link = [node, {"node": node}]
copied = copy.deepcopy(node)
print(copied is node, copied.link[0] is copied, copied.link[1]["node"] is copied)
print(copy.copy(node).link is node.link)

letters = (letter for letter in "ab")
print(next(letters))
for value in (letters, sys, open(os.devnull)):
    for make in (copy.copy, copy.deepcopy, lambda value: copy.deepcopy({"key": value})):
        try:
            make(value)
        except TypeError as error:
            print(error)
