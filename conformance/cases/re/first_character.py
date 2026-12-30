# behaviour: re.search.finds-patterns-that-start-with-a-condition
# behaviour: re.search.rounds-of-a-possessive-repeat-are-final
import re

for pattern, text in [
    ("()((?(1)a))b", "baaba"), ("(a?)(?(1)a)b", "baaba"), ("()(?(1)a|c)b", "xab"), (r"()(?:\1a)b", "xab"), ("(x)?(?(1)y|z)", "aaz"),
    ("(a+){4}+", "aaaa"), ("(?:a+){2}+", "aaaa"), ("(?:ab|a)*+b", "aab"), ("(?:ab|a)*+c", "aabac"), ("(?:a|ab){2}+c", "abac"),
]:
    print(re.search(pattern, text) is None, pattern, text, [match.regs for match in re.finditer(pattern, text)])
