# behaviour: contextlib.contextmanager.works-on-methods-and-as-a-decorator
# behaviour: contextlib.ContextDecorator.wraps-a-function
from contextlib import ContextDecorator, contextmanager


@contextmanager
def tag(name="p"):
    """Write a tag."""
    print(f"<{name}>")
    try:
        yield name
    finally:
        print(f"</{name}>")


class Page:
    title = "page"

    @contextmanager
    def section(self, name, *, level=1):
        yield f"{self.title}/{name}/{level}"

    @classmethod
    @contextmanager
    def shared(cls):
        yield cls.__name__

    @tag("method")
    def show(self, text):
        return self.title + text


@tag("b")
def add(first, second=2):
    """Add two numbers."""
    return first + second


class Log(ContextDecorator):
    def __enter__(self):
        print("start")
        return self

    def __exit__(self, kind, error, trace):
        print("stop", kind)


@Log()
def divide(first, second):
    return first // second


print(tag.__name__, tag.__doc__, add.__name__, add.__doc__)
with Page().section("intro", level=3) as section, Page.shared() as shared:
    print(section, shared)
print(Page().show("!"))
# Every call enters a new context.
print(add(1), add(1, second=5))
print(divide(7, 2))
try:
    divide(1, 0)
except ZeroDivisionError as error:
    print(type(error).__name__, error.args)
