# behaviour: difflib.ndiff.marks-changes-inside-lines
from difflib import Differ, IS_CHARACTER_JUNK, IS_LINE_JUNK, ndiff, restore

before = "one\ntwo\nthree\nfour words in here\n\ttab\n".splitlines(True)
after = "ore\ntree\nemu\nfour wordy in there\n\t tab\n".splitlines(True)
delta = list(ndiff(before, after))
print("".join(delta), end="")
print(list(restore(delta, 1)) == before, list(restore(delta, 2)) == after)
print("".join(Differ().compare(["  1. Beautiful is better.\n", "\n", "end"], ["  1. Beauty is better!\n", "end"])))
print(IS_LINE_JUNK("  # \n"), IS_LINE_JUNK("text"), IS_CHARACTER_JUNK("\t"), IS_CHARACTER_JUNK("x"))
try:
    list(restore(delta, 3))
except ValueError as error:
    print(error)
