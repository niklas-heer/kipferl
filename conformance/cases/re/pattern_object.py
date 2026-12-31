# behaviour: re.Pattern.flags.combines-inline-and-argument-flags
# behaviour: re.Pattern.groupindex.maps-names-to-numbers
# behaviour: re.Pattern.fullmatch.needs-the-whole-string
# known-failure: Pattern.groupindex is a dict that the program can change, not a read-only mapping
# known-signature: the output matches, but the claimed symbol gives object in CPython and dict in Kipferl
# known-about: re.Pattern.groupindex
# known-when: the program changes the groupindex of a pattern or checks its type
import re

pattern = re.compile(r"(?i)(?P<word>[a-z]+)(\d*)", re.MULTILINE)
print(repr(pattern), pattern.flags, pattern.groups, dict(pattern.groupindex))
print(repr(re.compile("a", re.I | re.S | re.X)), repr(re.compile(b"a\n")), repr(re.compile("a", re.A)))
print(pattern.fullmatch("AB12"), pattern.fullmatch("AB12!"), pattern.fullmatch("xAB12!", 1, 5))
print(pattern.match("  ab"), pattern.match("  ab", 2), pattern.search("  ab", 3).span())
print(re.compile("^b").search("ab", 1), re.compile("b$").search("abc", 0, 2))
print(re.compile("a") == re.compile("a"), re.compile("a") == re.compile("a", re.I), re.compile("a") == 1)
print(len({re.compile("a"), re.compile("a"), re.compile("b")}))
print(re.compile(pattern) is pattern, re.search(pattern, "x9").group(2))
try:
    re.compile(pattern, re.I)
except ValueError as error:
    print(error)
