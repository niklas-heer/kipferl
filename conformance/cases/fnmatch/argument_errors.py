# behaviour: fnmatch.filter.refuses-names-of-another-type
# behaviour: fnmatch.fnmatchcase.refuses-arguments-of-another-type
# behaviour: fnmatch.translate.refuses-patterns-without-a-length
import fnmatch


def show(call, *arguments):
    try:
        print(call(*arguments))
    except TypeError as error:
        print(error)


show(fnmatch.filter, ["alpha", "beta"], "al*")
show(fnmatch.filter, ["alpha", ["value"]], "al*")
show(fnmatch.filter, ["alpha", 42], "al*")
show(fnmatch.filter, [b"alpha"], "al*")
show(fnmatch.filter, ["alpha"], 1)
show(fnmatch.filter, 1, "*")
show(fnmatch.fnmatchcase, "name", 1)
show(fnmatch.fnmatchcase, 1, "name")
show(fnmatch.translate, 1)
