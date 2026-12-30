# behaviour: re.sub.expands-group-references
# behaviour: re.sub.calls-a-function-per-match
# behaviour: re.subn.counts-replacements
import re

print(re.sub(r"(\w+) (\w+)", r"\2 \1", "hello world"))
print(re.sub(r"(?P<a>\w)(?P<b>\w)", r"\g<b>\g<a>\g<0>\g<1>0", "abcd"))
print(re.sub("a", r"\\\n\t\x41"[:4] + "x", "banana", count=2))
print(re.sub(r"\d+", lambda found: str(int(found.group()) * 2), "3 cats, 12 dogs"))
print(re.sub(r"\d", lambda found: None, "a1b2"))
print(re.sub("x*", "-", "abxd"), re.sub("", "-", "abc"), re.sub("b|(a)", r"[\1]", "ab"))
print(re.subn("a", "b", "banana"), re.subn("z", "b", "banana"), re.subn("a", "", "banana", 1))
print(re.sub(b"a", b"\\g<0>!", b"banana"), re.sub("é+", "e", "éétéü"))
print(re.sub("(?m)^", "> ", "one\ntwo"))
for template in (r"\2", r"\g<x>", r"\g<1", r"\q", r"\g<>", r"\g<1a>", r"\400"):
    try:
        print(re.sub("(a)", template, "a"))
    except (re.error, IndexError) as error:
        print(type(error).__name__, error)
try:
    re.sub("a", lambda found: 5, "xax")
except TypeError as error:
    print(error)
