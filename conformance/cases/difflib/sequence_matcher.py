# behaviour: difflib.SequenceMatcher.finds-matching-blocks
from difflib import SequenceMatcher, get_close_matches

matcher = SequenceMatcher(None, "qabxcd", "abycdf")
print(matcher.get_matching_blocks(), matcher.ratio(), matcher.quick_ratio(), matcher.real_quick_ratio())
for tag, left_start, left_end, right_start, right_end in matcher.get_opcodes():
    print(tag, matcher.a[left_start:left_end], matcher.b[right_start:right_end])
match = matcher.find_longest_match()
print(match, match.a, match.size, SequenceMatcher(lambda x: x == " ", " abcd", "abcd abcd").find_longest_match(0, 5, 0, 9))
print([len(group) for group in SequenceMatcher(None, list(range(50)), [n for n in range(50) if n % 20]).get_grouped_opcodes(2)])
print(round(SequenceMatcher(None, "tide", "diet").ratio(), 3), SequenceMatcher(None, "", "").ratio())
long = "x" * 150 + "abc" * 30
print(len(SequenceMatcher(None, long, long).bpopular), SequenceMatcher(None, long, long, autojunk=False).ratio())
print(get_close_matches("appel", ["ape", "apple", "peach", "puppy"]), get_close_matches("zzz", ["a"]))
print(get_close_matches("status", ["stats", "stash", "start", "status"], n=2, cutoff=0.5))
try:
    get_close_matches("a", ["a"], n=0)
except ValueError as error:
    print(error)
