# behaviour: re.split.keeps-captured-separators
# behaviour: re.findall.returns-groups-or-text
# behaviour: re.finditer.yields-matches-in-order
import re

print(re.split(r"\s*,\s*", "a , b,c"), re.split(r"(-)|(\+)", "a-b+c"), re.split(",", "a,b,c", maxsplit=1))
print(re.split("x*", "axbc"), re.split(r"\b", "one two"), re.split(",", ""), re.split(",", "a,b", -1))
print(re.findall(r"\w+", "a bc"), re.findall(r"(\w)(\d)?", "a1b"), re.findall(r"(\w)\d", "a1b2"), re.findall("", "ab"))
print([found.span() for found in re.finditer(r"\d*", "a12b")])
print([found.group() for found in re.compile("..").finditer("abcdef", 1, 5)])
iterator = re.finditer("a", "aa")
print(next(iterator).start(), next(iterator).start())
try:
    next(iterator)
except StopIteration as error:
    print(type(error).__name__, error.args)
print(re.findall(b"\\w", b"a\xffb"), re.findall(r"\w", "aéß中_-"))
