# behaviour: re.search.supports-lookaround
# behaviour: re.search.supports-backreferences
# behaviour: re.search.supports-conditionals-and-atomic-groups
# behaviour: re.VERBOSE.ignores-whitespace-and-comments
# known-failure: flags are plain numbers instead of re.RegexFlag
# known-signature: the output matches, but the claimed symbol gives object in CPython and int in Kipferl
# known-about: re.VERBOSE, re.RegexFlag
# known-when: the program prints the value, checks its type or uses an attribute such as .name or .value
import re

print(re.findall(r"(?<=\$)\d+(?!\d|%)", "5 $42 $7% $100"), re.findall(r"(?<!\w)\w(?=\.)", "a. bc. d."))
print(re.search(r'''(['"])(.*?)\1''', "say \"it's\" now").groups(), re.search(r"(?P<q>.)(?P=q)", "abccd").span())
print(re.findall(r"(<)?(\w+@\w+)(?(1)>|$)", "<a@b> <c@d x@y"), re.search(r"(?>a+)ab", "aaab"), re.search("a*+a", "aaa"))
number = re.compile(r"""
    (?P<whole> \d+ )   # before the point
    (?: \. (?P<part> [0-9 ]* ) )?  # after it
    \ end \# """, re.VERBOSE)
print(number.search("x 12.5 7 end#").groupdict())
print(re.findall(r"^\w+$", "one\ntwo\n", re.M), re.findall(r"a.b", "a\nb a-b", re.S), re.findall("(?i:A)b", "ab aB"))
print(re.findall(r"\w+", "né ok", re.ASCII), re.findall(r"[^\W\d_]+", "a1_é"), re.findall(r"[]a-c-]+", "x]b-d"))
print(re.search(r"\Aab\Z", "ab\n"), re.search("ab$", "ab\n").span(), re.search(r"\x41\u00e9\101\0", "AéA\0").span())
print(re.findall("a{2}|b{1,}|c{,2}d|e{,}f{", "aabbccdef{"), re.findall("a{2,3}?", "aaaaa"))
print(re.match(r"(a|b)*?c", "abac").groups(), re.match(r"(?:(a)|b)*", "ab").groups())
