# behaviour: difflib.HtmlDiff.builds-a-side-by-side-table
from difflib import HtmlDiff

before = ["same <tag>", "old line & more", "\ttabbed", "a very long line that needs to wrap somewhere", "gone"]
after = ["same <tag>", "new line & more", "\ttabbed", "a very long line which needs to wrap somewhere"]
print(HtmlDiff(tabsize=4, wrapcolumn=20).make_table(before, after, "before", "after"))
print(HtmlDiff().make_file(before, after, context=True, numlines=1))
