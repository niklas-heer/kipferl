# behaviour: builtins.delattr.does-not-find-attributes-of-the-class
class Page:
    title = "home"

    def show(self):
        return self.title


page = Page()
print(page.show())
for thing, name in (
    (page, "title"),
    (page, "show"),
    (page, "other"),
    (Page, "other"),
    (ValueError("a"), "add_note"),
    ("text", "join"),
    ([], "append"),
    ("text", "other"),
):
    try:
        delattr(thing, name)
    except AttributeError as error:
        print(type(error).__name__, error)
page.title = "mine"
del page.title
print(page.title)
