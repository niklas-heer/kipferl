# behaviour: re.error.describes-the-problem
# behaviour: re.compile.rejects-invalid-patterns
import re

for pattern in ["(", "a)", "[a", "*a", "a**", "(?P<n>a)(?P<n>b)", "(?P<1>a)", "(?P=x)", r"\1", r"(a\1)", "[b-a]", r"\q", "(?z)",
                "a(?i)b", "(?<=a+)b", "a{3,2}", "(?", "(?P", r"\x1", "a\\", "x\n(y", "(?P<a", "(?(2)a)", "(?i-i:a)"]:
    try:
        re.compile(pattern)
        print(repr(pattern), "compiles")
    except re.error as error:
        print(repr(pattern), error, "|", error.msg, error.pos, error.lineno, error.colno, error.pattern == pattern)
for call in [lambda: re.match("a", b"a"), lambda: re.match(b"a", "a"), lambda: re.match("a", 5), lambda: re.compile(5)]:
    try:
        call()
    except TypeError as error:
        print(error)
print(issubclass(re.error, Exception), re.error("only text").args, re.error("text", "pattern", 2).args)
