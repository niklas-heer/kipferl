# behaviour: builtins.repr.self-containing-containers
values = [1]
values.append(values)
print(repr(values))
print(str(values))
print(f"{values}")
print([values, values])

table = {"a": 1}
table["me"] = table
print(repr(table))
print([table])

inner = []
pair = (1, inner)
inner.append(pair)
print(repr(pair))
print(repr(inner))

nested = {"items": []}
nested["items"].append(nested)
print(repr(nested))
print(repr(nested["items"]))


class Holder:
    def __init__(self):
        self.members = {self}

    def __repr__(self):
        return repr(self.members)


holder = Holder()
print(repr(holder.members))


class Table(dict):
    pass


own = Table(a=1)
own["me"] = own
print(repr(own))


class Failing:
    def __repr__(self):
        raise ValueError("no text")


# A repr that fails must not leave the containers marked as being printed.
broken = [1, {"key": (Failing(),)}]
try:
    print(repr(broken))
except ValueError as error:
    print(error.args)
broken[1]["key"] = 2
print(repr(broken))
print(repr(values), values == values)
