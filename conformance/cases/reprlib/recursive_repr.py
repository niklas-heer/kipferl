# behaviour: reprlib.recursive_repr.replaces-a-repeated-object
import reprlib


class Node:
    def __init__(self):
        self.children = [self, 1]

    @reprlib.recursive_repr()
    def __repr__(self):
        """Show the children."""
        return "Node(" + ", ".join(repr(child) for child in self.children) + ")"


class Marked:
    @reprlib.recursive_repr("<again>")
    def __repr__(self):
        return f"Marked({self!r}, {self!r})"


node = Node()
print(repr(node), repr(node), repr(Marked()))
print(Node.__repr__.__name__, Node.__repr__.__doc__)
