# behaviour: pickle.loads.keeps-cycles-and-shared-objects
import pickle


class Node:
    def __init__(self, link=None):
        self.link = link


class ByState(Node):
    def __getstate__(self):
        return {"link": self.link}


class ByReduce(Node):
    def __reduce__(self):
        return ByReduce, (), {"link": self.link}


class Tree(dict):
    pass


for protocol in range(6):
    results = []
    for kind in (Node, ByState, ByReduce):
        node = kind()
        node.link = [node, {"node": node}, (node,)]
        copied = pickle.loads(pickle.dumps(node, protocol))
        results.append(copied.link[0] is copied and copied.link[1]["node"] is copied and copied.link[2][0] is copied)
    items = []
    pair = items, 1, 2, 3
    short = (items,)
    items.extend([pair, short, items])
    copied = pickle.loads(pickle.dumps(pair, protocol))
    results.append(copied[0][0] is copied and copied[0][1][0] is copied[0] and copied[0][2] is copied[0])
    shared = Node()
    left, right = pickle.loads(pickle.dumps((shared, [shared]), protocol))
    results.append(left is right[0] and left is not shared)
    print(protocol, results)

for protocol in range(2, 6):
    tree = Tree()
    tree["self"] = tree
    tree.name = tree
    copied = pickle.loads(pickle.dumps(tree, protocol))
    print(protocol, copied["self"] is copied and copied.name is copied)
