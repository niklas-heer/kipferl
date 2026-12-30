# behaviour: copy.deepcopy.copies-an-object-that-holds-its-own-names
# behaviour: pickle.dumps.writes-an-object-that-holds-its-own-names
import copy
import pickle


class Node:
    pass


node = Node()
node.value = [1]
node.names = node.__dict__

copied = copy.deepcopy(node)
print(sorted(copied.names), copied.names is not node.names)
print(copied.names["names"] is copied.names, copied.names["value"] is copied.value, copied.value is not node.value)

names = copy.deepcopy(node.__dict__)
print(sorted(names), names["names"] is names)

pair = copy.deepcopy([node.__dict__, node, node.__dict__])
print(pair[0] is pair[2], pair[1].names is pair[0])

for protocol in range(6):
    loaded = pickle.loads(pickle.dumps(node, protocol))
    print(protocol, sorted(loaded.names), loaded.names["names"] is loaded.names, loaded.names["value"] is loaded.value)
    loaded = pickle.loads(pickle.dumps([node.__dict__, node, node.__dict__], protocol))
    print(loaded[0] is loaded[2], loaded[1].names is loaded[0])
