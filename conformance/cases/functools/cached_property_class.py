# behaviour: functools.cached_property.is-a-descriptor-with-a-name
from functools import cached_property


class Page:
    @cached_property
    def body(self):
        "The text."
        return "body"


class Late:
    pass


def one(self):
    return 1


Late.body = cached_property(one)
print(type(Page.body).__name__, Page.body.attrname, Page.body.__doc__, Page.body.func.__name__)
print(one(None), isinstance(Page.__dict__["body"], cached_property), Page().body)
for action in (lambda: delattr(Page(), "body"), lambda: Late().body):
    try:
        action()
    except (AttributeError, TypeError) as error:
        print(type(error).__name__, error)
try:
    class Twice:
        first = second = cached_property(one)
except TypeError as error:
    print(type(error).__name__, error, error.__notes__)
