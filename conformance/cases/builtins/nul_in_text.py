# behaviour: builtins.str.nul-characters-inside
texts = ["a\0b", "a\0c", "a", "\0", "", "b", "\0b", "ä\0", "a\0", "a\0\0", "abc"]
for left in map(str, texts):
    print(repr(left), len(left), [left in right for right in texts], [left == right for right in texts])
    print([left < right for right in texts], [left <= right for right in texts], [left > right for right in texts])
    print([right.find(left) for right in texts], [right.rfind(left) for right in texts], [right.count(left) for right in texts])
    print([right.startswith(left) for right in texts], [right.endswith(left) for right in texts])
    print([right.replace(left, "-\0-", 2) for right in texts if left], [right.replace("\0", left) for right in texts])
    print([right.split(left) for right in texts if left], [right.partition(left) for right in texts if left])
    print([left + right for right in texts][:3], left * 2, left.strip("\0"), left.upper(), left.encode(), left[::-1], left.center(6, "\0"))
print("\0" in "abc", "c" in "ab\0c", sorted(texts), max(texts), min(texts))
print(len(set(texts)), len({hash(text) for text in texts}) == len(texts), "\0".join(["x", "y"]), "a\0b".splitlines(), "x\0 y".split())
numbers = {text: index for index, text in enumerate(texts)}
print(numbers, [numbers[text] for text in texts], "a\0d" in numbers, numbers.get("a\0b\0"))
print("%s|%r|%5s" % ("a\0", "\0", "\0"), "{}|{:>3}".format("a\0b", "\0"), int("1"), ord("\0"), chr(0) == "\0")
try:
    print(int("1\0"))
except ValueError as error:
    print(error)
try:
    print(float("1\0"))
except ValueError as error:
    print(error)
