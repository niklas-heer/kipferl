# behaviour: dataclasses.dataclass.prints-recursive-instances
from dataclasses import dataclass, field
from typing import Optional


@dataclass
class Node:
    name: str
    parent: Optional["Node"] = None
    children: list["Node"] = field(default_factory=list)


root = Node("root")
root.children.append(Node("leaf", root))
print(root)
