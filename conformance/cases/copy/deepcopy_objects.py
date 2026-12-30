# behaviour: copy.deepcopy.objects-and-sets
import copy


class Node:
    def __init__(self, name):
        self.name = name
        self.children = []
        self.parent = None


root = Node("root")
child = Node("child")
child.parent = root
root.children.append(child)

twin = copy.deepcopy(root)
print(type(twin).__name__, twin.name, twin is root)
print(twin.children is root.children, twin.children[0] is child)
print(twin.children[0].parent is twin)
twin.children[0].name = "changed"
print(child.name)

group = {1, 2}
other = copy.deepcopy(group)
other.add(3)
print(sorted(group), sorted(other), other is group)

shared = [1]
pair = copy.deepcopy([shared, shared])
print(pair[0] is pair[1], pair[0] is shared)

print(copy.deepcopy(len) is len, copy.deepcopy(Node) is Node)
fixed = (1, "a", (2, 3))
print(copy.deepcopy(fixed) is fixed)
changing = (1, [2])
print(copy.deepcopy(changing) is changing, copy.deepcopy(changing))


class Failure(Exception):
    pass


failure = copy.deepcopy(Failure("text", [1]))
print(type(failure).__name__, failure.args)
