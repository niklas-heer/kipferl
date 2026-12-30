# behaviour: builtins.dict.finds-a-string-by-an-equal-object
class Name:
    def __init__(self, text):
        self.text = text

    def __hash__(self):
        return hash(self.text)

    def __eq__(self, other):
        return self.text == f"{other}"

    def __str__(self):
        return self.text


class Table(dict):
    pass


table = dict([("ok", 1), ("a name longer than the inline limit", 2)])
print(table[Name("ok")], table.get(Name("a name longer than the inline limit")), Name("no") in table, str(Name("shown")))
texts = {"ok"}
print({Name("ok"): 4}["ok"], Name("ok") in texts, len({"ok": 1, Name("ok"): 2}))
print(Table(a=1) == Table(a=1), Table(a=1) == {"a": 1}, {"a": 1} == Table(a=1), Table(a=1) != Table(a=2))
print(Table(a=1) != Table(a=1), Table() == [])
