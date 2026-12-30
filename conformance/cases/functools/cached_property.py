# behaviour: functools.cached_property.computes-once-per-instance
from functools import cached_property


class Page:
    def __init__(self, url):
        self.url = url
        self.loads = 0

    @cached_property
    def body(self):
        self.loads += 1
        return f"<{self.url}>"


page, other = Page("a"), Page("b")
print(page.body, page.body, page.loads, other.loads, other.body, "body" in page.__dict__)
page.body = "changed"
print(page.body, page.loads)
del page.body
print(page.body, page.loads)
