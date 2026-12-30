# behaviour: fnmatch.fnmatch.follows-shell-patterns
# behaviour: fnmatch.filter.keeps-matching-names
import fnmatch

for name, pattern in [("a.py", "*.py"), ("a.py", "?.p[xy]"), ("ab", "a[!b]"), ("]", "[]]"), ("[a", "[a"), ("a\nb", "a*"), ("A", "a")]:
    print(repr(name), pattern, fnmatch.fnmatch(name, pattern), fnmatch.fnmatchcase(name, pattern))
print(fnmatch.filter(["a.py", "b.txt", "c.py"], "*.py"))
