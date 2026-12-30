# behaviour: keyword.kwlist.lists-the-keywords-of-python
# behaviour: keyword.iskeyword.accepts-only-hard-keywords
# behaviour: keyword.issoftkeyword.accepts-only-soft-keywords
import keyword

print(keyword.kwlist)
print(keyword.softkwlist)
for word in (*keyword.kwlist, *keyword.softkwlist, "", "none", "true", "If", "if ", "print", "exec", 1, None):
    print(repr(word), keyword.iskeyword(word), keyword.issoftkeyword(word))
for name in ("total", "class", "2nd", "match"):
    print(name, name.isidentifier() and not keyword.iskeyword(name))
for check in (keyword.iskeyword, keyword.issoftkeyword):
    try:
        check([])
    except TypeError as error:
        print(error)
