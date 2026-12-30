# behaviour: syntax.Is.long-and-short-strings-differ
long = "q" * 18
short = "".join(["a", "b"])
empty = "".join([])
print(long is empty, empty is long, long is long)
words = [empty, short]
print(long in words, [long].count(empty), {empty: 1}.get(long), long == empty)
names = [str(number) * 20 for number in range(2000)]
print(sum(name is empty for name in names), sum(name is short for name in names), sum(name in words for name in names))
