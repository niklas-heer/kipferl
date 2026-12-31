# behaviour: difflib.context_diff.marks-changes-with-context
# behaviour: difflib.HtmlDiff.make_file.is-a-whole-page
import difflib

old = ["one\n", "two\n", "three\n", "four\n", "five\n", "six\n"]
new = ["one\n", "2\n", "three\n", "five\n", "six\n", "seven\n"]
print("".join(difflib.context_diff(old, new, "old.txt", "new.txt", "yesterday", "today", n=1)))
print(list(difflib.context_diff(old, old)), list(difflib.context_diff([], ["a"], lineterm="")))
page = difflib.HtmlDiff().make_file(old, new, "Old <1>", "New")
print(page)
