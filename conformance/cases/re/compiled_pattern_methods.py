# behaviour: re.Pattern.match.looks-only-at-the-start
# behaviour: re.Pattern.fullmatch.needs-the-whole-text
# behaviour: re.Pattern.search.finds-the-first-place
# behaviour: re.Pattern.findall.gives-groups-instead-of-matches
# behaviour: re.Pattern.finditer.gives-every-match-with-its-place
# behaviour: re.Pattern.sub.replaces-with-text-or-a-function
# behaviour: re.Match.shows-place-and-text
import re

word = re.compile(r"([a-z]+)(\d*)")
for text in ("ab12 cd", "12 ab", "", "x"):
    found = [word.match(text), word.search(text), word.fullmatch(text)]
    print(repr(text), [match and match.group() for match in found])
match = word.search("-- ab12", 4)
print(type(match) is re.Match, match, match.groups(), match.span(2), match[1], match.start(), match.lastindex)
print(word.match("--ab", 2), word.search("ab12", 0, 3), word.fullmatch("--ab1--", 2, 5))
print(word.findall("a1 b c22"), re.compile("[a-z]").findall("a1b"), re.compile("(x)").findall(""), re.compile("a*").findall("baa"))
print([(m.span(), m.group(1)) for m in word.finditer("a1 bc")], [m.start() for m in re.compile("").finditer("ab")])
print(word.sub("<\\2\\1>", "a1 b c22"), word.sub(r"\g<1>0", "a1 b", 1), word.sub("", "a1 b", count=1))
print(word.sub(lambda m: m.group().upper(), "a1 b"), re.compile("x*").sub("-", "abxd"), word.sub("n", "123"))
line = re.compile(r"^(?P<key>\w+)\s*=\s*(?P<value>.*)$", re.MULTILINE | re.IGNORECASE)
print([m.groupdict() for m in line.finditer("A = 1\nbad\nb=two words")])
for bad in ("\\3", "\\g<no>"):
    try:
        word.sub(bad, "a1")
    except (re.error, IndexError) as error:
        print(type(error).__name__, error)
