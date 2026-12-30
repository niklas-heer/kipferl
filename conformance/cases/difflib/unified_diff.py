# behaviour: difflib.unified_diff.shows-changed-hunks
from difflib import context_diff, unified_diff

before = [f"line {number}\n" for number in range(1, 21)]
after = [line for line in before if line != "line 4\n"]
after[1] = "line two\n"
after.insert(15, "new line\n")
print("".join(unified_diff(before, after, "before.txt", "after.txt")), end="")
print("".join(unified_diff(before, after, "a", "b", "2024-01-01", "2024-01-02", n=1)), end="")
print("".join(context_diff(before, after, "before.txt", "after.txt", n=1)), end="")
print(list(unified_diff(["same"], ["same"])), list(unified_diff([], ["x"], lineterm="")), list(unified_diff(["x"], [], lineterm="")))
print("\n".join(unified_diff("a b c".split(), "a c d".split(), lineterm="", n=0)))
for wrong in (([1], ["a"]), (["a"], [b"a"])):
    try:
        list(unified_diff(*wrong))
    except TypeError as error:
        print(error)
