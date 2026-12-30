# behaviour: dataclasses.field.default_factory-makes-a-new-value
# known-failure: dataclasses.field() does not exist
# known-signature: ModuleNotFoundError: No module named 'dataclasses.field'; 'dataclasses' is not a package
from dataclasses import dataclass, field


@dataclass
class Entry:
    name: str
    tags: list = field(default_factory=list)
    hidden: int = field(default=3, repr=False, compare=False)


first, second = Entry("a"), Entry("b", ["x"], 4)
first.tags.append("only here")
print(first, second, Entry("a"))
print(first.hidden, second.hidden, Entry("b", ["x"]) == second)
