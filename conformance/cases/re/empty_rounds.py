# behaviour: re.match.repeats-that-match-nothing-keep-their-groups
# behaviour: re.fullmatch.repeats-that-match-nothing-keep-their-groups
import re

for pattern in [
    "(?:a?){3}", "(a|b?){5}", "(?:(a)|b?){4}", r"(?:(a)|\b){6}", "(?:|a){3}", "(?:()|(a)){3}", "(?:(a)|()){3}", "(?:a??){4}b",
    "(b?+.*){5}b", "(((?(2)a)|){6})b", "(?:(?=(a))){7}a", "(?:a?){3,}?b", "((a?){3}|b){2}", "(?:(a?)(b?)){4}", "(a?|b){3,5}?b",
]:
    for text in ["", "a", "aab", "ab", "abb", "bab"]:
        for function in (re.match, re.fullmatch):
            match = function(pattern, text)
            print(pattern, repr(text), match and (match.regs, match.lastindex))
